import { createHash } from "node:crypto";
import { z } from "zod";
import type { Database } from "../db.js";
import type { AppConfig } from "../config.js";
import { completeChat } from "../ai/router.js";
import { PLAN_SYSTEM_PROMPT } from "./prompts.js";
import { classifyRisk, needsApproval } from "./risk.js";
import type { AgentPlan, PlannedStep } from "@kaal/contracts";

const PlanSchema = z.object({
  summary: z.string().min(1).max(2000),
  steps: z.array(z.object({
    title: z.string().min(1).max(180),
    description: z.string().min(1).max(1200),
    risk: z.enum(["low", "medium", "high"]),
    environment: z.enum(["cloud", "cloud_browser", "windows_local"]),
    requiresApproval: z.boolean().default(false),
    proposedAction: z.string().max(2000).optional(),
    dependsOn: z.array(z.number().int().min(0).max(11)).default([])
  })).min(1).max(12),
  limitations: z.array(z.string().max(500)).max(20).default([])
});

export interface CreatedPlan {
  taskId: string;
  status: "paused" | "awaiting_approval";
  plan: AgentPlan;
  provider: { id: string; name: string; model: string; fallbackUsed: boolean };
}

export async function createTaskPlan(db: Database, config: AppConfig, input: {
  workspaceId: string; userId: string; objective: string; providerOverride?: string;
}): Promise<CreatedPlan> {
  const reply = await completeChat(config.providers, [
    { role: "system", content: PLAN_SYSTEM_PROMPT },
    { role: "user", content: `Prepare a safe, realistic plan for this objective. Do not execute it.\n\n${input.objective}` }
  ], {
    ...(input.providerOverride ? { providerOverride: input.providerOverride } : {}),
    needsJson: true,
    timeoutMs: config.modelTimeoutMs,
    maxTokens: config.maxModelTokens
  });

  const parsed = PlanSchema.parse(JSON.parse(reply.content));
  const limitations = [...parsed.limitations];
  if (parsed.steps.some((step) => step.environment === "windows_local")) {
    limitations.push("Windows local execution is not enabled in this foundation release; pair a companion only after its permission and device review milestone.");
  }
  if (parsed.steps.some((step) => step.environment === "cloud_browser")) {
    limitations.push("Isolated cloud-browser execution is planned but is not yet available in this release.");
  }

  const normalizedSteps: PlannedStep[] = parsed.steps.map((step) => {
    const content = [step.title, step.description, step.proposedAction ?? ""].join(" ");
    const risk = classifyRisk(content, step.risk);
    return {
      title: step.title,
      description: step.description,
      risk,
      environment: step.environment,
      requiresApproval: needsApproval(content, step.requiresApproval, risk),
      ...(step.proposedAction ? { proposedAction: step.proposedAction } : {}),
      dependsOn: step.dependsOn.filter((dependency) => dependency < parsed.steps.length)
    };
  });
  const requiresApproval = normalizedSteps.some((step) => step.requiresApproval);
  const status = requiresApproval ? "awaiting_approval" : "paused";
  const plan: AgentPlan = { summary: parsed.summary, steps: normalizedSteps, limitations };

  const taskId = await db.begin(async (tx) => {
    const [task] = await tx`
      INSERT INTO tasks (workspace_id, user_id, objective, status, plan, pause_reason)
      VALUES (${input.workspaceId}::uuid, ${input.userId}::uuid, ${input.objective}, ${status}, ${tx.json(plan)}, ${requiresApproval ? null : "Plan prepared; execution adapters are not enabled yet."})
      RETURNING id
    `;
    const id = String((task as { id: string }).id);
    for (let index = 0; index < normalizedSteps.length; index += 1) {
      const step = normalizedSteps[index]!;
      const exactAction = JSON.stringify({ title: step.title, description: step.description, environment: step.environment, proposedAction: step.proposedAction ?? null });
      const actionHash = createHash("sha256").update(exactAction).digest("hex");
      const [stepRow] = await tx`
        INSERT INTO task_steps (task_id, step_order, title, description, status, risk_level, environment, requires_approval, proposed_action, depends_on, action_hash)
        VALUES (${id}::uuid, ${index}, ${step.title}, ${step.description}, ${step.requiresApproval ? "awaiting_approval" : "pending"}, ${step.risk}, ${step.environment}, ${step.requiresApproval}, ${step.proposedAction ?? null}, ${step.dependsOn}, ${actionHash})
        RETURNING id
      `;
      if (step.requiresApproval) {
        await tx`
          INSERT INTO approvals (workspace_id, task_id, step_id, action_hash)
          VALUES (${input.workspaceId}::uuid, ${id}::uuid, ${(stepRow as { id: string }).id}::uuid, ${actionHash})
        `;
      }
    }
    await tx`
      INSERT INTO audit_events (workspace_id, actor_user_id, task_id, action, resource_type, resource_id, metadata)
      VALUES (${input.workspaceId}::uuid, ${input.userId}::uuid, ${id}::uuid, 'task.plan.created', 'task', ${id}, ${tx.json({ steps: normalizedSteps.length, requiresApproval })})
    `;
    return id;
  });

  return { taskId, status, plan, provider: { id: reply.providerId, name: reply.providerName, model: reply.model, fallbackUsed: reply.fallbackUsed } };
}
