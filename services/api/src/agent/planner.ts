import { createHash } from "node:crypto";
import { z } from "zod";
import type { Database } from "../db.js";
import type { AppConfig } from "../config.js";
import { completeChat } from "../ai/router.js";
import { PLAN_SYSTEM_PROMPT } from "./prompts.js";
import { classifyRisk, needsApproval } from "./risk.js";
import type { AgentPlan, PlannedStep } from "@kaal/contracts";
import { getTool, listToolDescriptions } from "../tools/registry.js";

const PlanSchema = z.object({
  summary: z.string().min(1).max(2000),
  steps: z.array(z.object({
    title: z.string().min(1).max(180), description: z.string().min(1).max(1200),
    risk: z.enum(["low", "medium", "high"]), environment: z.enum(["cloud", "cloud_browser", "windows_local"]),
    requiresApproval: z.boolean().default(false), proposedAction: z.string().max(2000).optional(),
    dependsOn: z.array(z.number().int().min(0).max(11)).default([]),
    toolId: z.string().max(100).nullable().optional(), toolInput: z.record(z.string(), z.unknown()).optional()
  })).min(1).max(12),
  limitations: z.array(z.string().max(500)).max(20).default([])
});
export interface CreatedPlan {
  taskId: string; status: "queued" | "paused" | "awaiting_approval"; plan: AgentPlan;
  provider: { id: string; name: string; model: string; fallbackUsed: boolean };
}

export async function createTaskPlan(db: Database, config: AppConfig, input: {
  workspaceId: string; userId: string; objective: string; providerOverride?: string;
}): Promise<CreatedPlan> {
  const [googleRows] = await db`
    SELECT count(*)::int AS total
    FROM oauth_connections
    WHERE workspace_id = ${input.workspaceId}::uuid AND user_id = ${input.userId}::uuid
      AND provider = 'google' AND status = 'active'
  `;
  const googleConnected = Number((googleRows as { total: number }).total) > 0;
  const descriptions = listToolDescriptions().filter(tool =>
    googleConnected || (!tool.id.startsWith("gmail.") && !tool.id.startsWith("calendar."))
  );
  const availableToolIds = new Set(descriptions.map(tool => tool.id));
  const reply = await completeChat(config.providers, [
    { role: "system", content: `${PLAN_SYSTEM_PROMPT}

Available executable KAAL tools:
${JSON.stringify(descriptions)}

For each step that can be completed by an available tool, set toolId to its exact identifier and toolInput to a JSON object matching its schema. For a manual or unsupported step, set toolId to null. Google tools are listed only when the owner has an active Google Workspace connection. Never invent tool identifiers or claim a manual step executed.` },
    { role: "user", content: `Prepare a safe plan for this objective. Do not execute it.\n\n${input.objective}` }
  ], { ...(input.providerOverride ? { providerOverride: input.providerOverride } : {}), needsJson: true, timeoutMs: config.modelTimeoutMs, maxTokens: config.maxModelTokens });

  const parsed = PlanSchema.parse(JSON.parse(reply.content));
  const limitations = [...parsed.limitations];
  if (parsed.steps.some(step => step.environment === "windows_local")) limitations.push("Windows local execution is not enabled; these steps remain manual.");
  if (parsed.steps.some(step => step.environment === "cloud_browser")) limitations.push("Isolated cloud-browser execution is not enabled; these steps remain manual.");

  for (let index = 0; index < parsed.steps.length; index += 1) {
    const dependencies = parsed.steps[index]!.dependsOn;
    if (dependencies.some(dependency => dependency >= parsed.steps.length || dependency === index)) {
      throw new Error("The generated plan contains an invalid step dependency.");
    }
  }
  const visiting = new Set<number>();
  const visited = new Set<number>();
  const visit = (index: number): void => {
    if (visiting.has(index)) throw new Error("The generated plan contains a dependency cycle.");
    if (visited.has(index)) return;
    visiting.add(index);
    for (const dependency of parsed.steps[index]!.dependsOn) visit(dependency);
    visiting.delete(index);
    visited.add(index);
  };
  parsed.steps.forEach((_step, index) => visit(index));

  const declaredTools = parsed.steps.map(step => step.toolId ? getTool(step.toolId) : undefined);
  const steps = parsed.steps.map((step, index) => {
    const hasManualDependency = step.dependsOn.some(dependency => !declaredTools[dependency]);
    const tool = !hasManualDependency && step.toolId ? declaredTools[index] : undefined;
    if (step.toolId && !getTool(step.toolId)) throw new Error(`Unknown KAAL tool: ${step.toolId}`);
    if (tool && !step.toolInput) throw new Error(`Tool '${tool.id}' requires toolInput.`);
    const toolInput = tool ? tool.inputSchema.parse(step.toolInput) as Record<string, unknown> : null;
    const phrase = [step.title, step.description, step.proposedAction ?? ""].join(" ");
    const risk = classifyRisk(phrase, tool?.risk ?? step.risk);
    const requiresApproval = Boolean(tool?.requiresApproval) || needsApproval(phrase, step.requiresApproval, risk);
    return { ...step, risk, environment: tool?.environment ?? step.environment, requiresApproval, toolId: tool?.id ?? null, toolInput, idempotent: tool?.idempotent ?? false };
  });

  const executable = steps.some(step => step.toolId !== null);
  const pendingApproval = steps.some(step => step.requiresApproval && step.toolId !== null);
  const status = !executable ? "paused" : pendingApproval ? "awaiting_approval" : "queued";
  if (!executable) limitations.push("No supported tool calls were generated; this plan is guidance and requires manual completion.");
  const plan: AgentPlan = {
    summary: parsed.summary,
    steps: steps.map(step => ({
      title: step.title,
      description: step.description,
      risk: step.risk,
      environment: step.environment,
      requiresApproval: step.requiresApproval,
      ...(step.proposedAction !== undefined ? { proposedAction: step.proposedAction } : {}),
      dependsOn: step.dependsOn
    })),
    limitations
  };

  const taskId = await db.begin(async tx => {
    const [task] = await tx`
      INSERT INTO tasks (workspace_id, user_id, objective, status, plan, pause_reason)
      VALUES (${input.workspaceId}::uuid, ${input.userId}::uuid, ${input.objective}, ${status}, ${tx.json(JSON.parse(JSON.stringify(plan)))}, ${!executable ? "No executable tools in this plan." : null})
      RETURNING id
    `;
    const id = String((task as { id: string }).id);
    for (let index = 0; index < steps.length; index += 1) {
      const step = steps[index]!;
      const exact = JSON.stringify({ toolId: step.toolId, toolInput: step.toolInput, title: step.title, description: step.description, environment: step.environment, proposedAction: step.proposedAction ?? null });
      const hash = createHash("sha256").update(exact).digest("hex");
      const [stored] = await tx`
        INSERT INTO task_steps (task_id, step_order, title, description, status, risk_level, environment, requires_approval, proposed_action, depends_on, action_hash, tool_id, tool_input, max_attempts)
        VALUES (${id}::uuid, ${index}, ${step.title}, ${step.description}, ${step.toolId ? (step.requiresApproval ? "awaiting_approval" : "pending") : "manual_required"}, ${step.risk}, ${step.environment}, ${step.requiresApproval && Boolean(step.toolId)}, ${step.proposedAction ?? null}, ${step.dependsOn.filter(dep => dep < steps.length)}, ${hash}, ${step.toolId}, ${step.toolInput ? tx.json(JSON.parse(JSON.stringify(step.toolInput))) : null}, ${step.idempotent ? 3 : 1})
        RETURNING id
      `;
      if (step.requiresApproval && step.toolId) {
        await tx`INSERT INTO approvals (workspace_id, task_id, step_id, action_hash) VALUES (${input.workspaceId}::uuid, ${id}::uuid, ${(stored as { id: string }).id}::uuid, ${hash})`;
      }
    }
    await tx`INSERT INTO audit_events (workspace_id, actor_user_id, task_id, action, resource_type, resource_id, metadata)
      VALUES (${input.workspaceId}::uuid, ${input.userId}::uuid, ${id}::uuid, 'task.plan.created', 'task', ${id}, ${tx.json({ steps: steps.length, executable, pendingApproval })})`;
    const [firstStep] = await tx`SELECT id FROM task_steps WHERE task_id = ${id}::uuid ORDER BY step_order LIMIT 1`;
    if (firstStep) await tx`INSERT INTO task_step_events (workspace_id, task_id, step_id, event_type, message)
      VALUES (${input.workspaceId}::uuid, ${id}::uuid, ${(firstStep as { id: string }).id}::uuid, 'task.created', 'KAAL created a validated execution plan.')`;
    return id;
  });
  return { taskId, status, plan, provider: { id: reply.providerId, name: reply.providerName, model: reply.model, fallbackUsed: reply.fallbackUsed } };
}
