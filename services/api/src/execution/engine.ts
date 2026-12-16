import type { Database } from "../db.js";
import type { AppConfig } from "../config.js";
import { getTool } from "../tools/registry.js";
import { evaluateCapability } from "@kaal/tool-engine";

const WORKSPACE_GRANTS = ["memory.search", "memory.create", "task.read", "gmail.read", "gmail.draft", "gmail.send", "calendar.read", "calendar.events.create", "drive.read", "database.read"];
const POLICY_MODE = "high_autonomy" as const;
const LEASE_SECONDS = 90;

export function canReplayStep(toolId: string | null, attempts: number, maxAttempts: number): boolean {
  const tool = toolId ? getTool(toolId) : undefined;
  return Boolean(tool?.idempotent && attempts < maxAttempts);
}

interface ClaimedStep {
  id: string; task_id: string; workspace_id: string; user_id: string;
  title: string; description: string; tool_id: string; tool_input: Record<string, unknown>;
  risk_level: "low" | "medium" | "high"; requires_approval: boolean; action_hash: string;
  attempts: number; max_attempts: number; lease_owner: string;
}

function safeJson(value: unknown): any {
  return JSON.parse(JSON.stringify(value ?? null));
}

export interface TaskCompletionEvidenceStep {
  step_order: number;
  title: string;
  tool_id: string;
  output: unknown;
}

export interface TaskCompletionResult {
  schemaVersion: 1;
  summary: string;
  completedAt: string;
  verification: {
    status: "not_independently_verified";
    message: string;
  };
  completedSteps: Array<{
    stepOrder: number;
    title: string;
    toolId: string;
    outputRecorded: boolean;
  }>;
}

/**
 * Build a deterministic completion report from persisted successful tool
 * responses. This deliberately does not claim that an external side effect
 * was independently verified.
 */
export function buildTaskCompletionResult(
  steps: ReadonlyArray<TaskCompletionEvidenceStep>,
  completedAt = new Date().toISOString()
): TaskCompletionResult {
  const completed = [...steps].sort((left, right) => left.step_order - right.step_order);
  if (completed.length === 0 || completed.some(step => !step.tool_id)) {
    throw new Error("A task cannot be marked complete without successful tool execution evidence.");
  }
  const count = completed.length;
  return {
    schemaVersion: 1,
    summary: `All ${count} authorized tool ${count === 1 ? "step" : "steps"} returned successfully.`,
    completedAt,
    verification: {
      status: "not_independently_verified",
      message: "This confirms that every registered tool call returned successfully. KAAL has not independently verified any external state change or downstream effect."
    },
    completedSteps: completed.map(step => ({
      stepOrder: step.step_order,
      title: step.title,
      toolId: step.tool_id,
      outputRecorded: step.output !== null && step.output !== undefined
    }))
  };
}

export async function recoverInterruptedSteps(db: Database): Promise<{ requeued: number; failed: number }> {
  const stale = await db`
    SELECT s.id, s.task_id, s.tool_id, s.attempts, s.max_attempts, t.workspace_id
    FROM task_steps s JOIN tasks t ON t.id = s.task_id
    WHERE s.status = 'running' AND (s.lease_expires_at IS NULL OR s.lease_expires_at < now())
    ORDER BY s.started_at ASC LIMIT 100
  `;
  let requeued = 0;
  let failed = 0;
  for (const raw of stale) {
    const row = raw as { id: string; task_id: string; tool_id: string | null; attempts: number; max_attempts: number; workspace_id: string };
    const canReplay = canReplayStep(row.tool_id, row.attempts, row.max_attempts);
    if (canReplay) {
      await db`UPDATE task_steps SET status = 'pending', lease_owner = NULL, lease_expires_at = NULL, error_code = NULL WHERE id = ${row.id}::uuid AND status = 'running'`;
      await db`UPDATE tasks SET status = 'queued', worker_id = NULL, updated_at = now() WHERE id = ${row.task_id}::uuid AND status <> 'cancelled'`;
      await db`INSERT INTO task_step_events (workspace_id, task_id, step_id, event_type, message, metadata)
        VALUES (${row.workspace_id}::uuid, ${row.task_id}::uuid, ${row.id}::uuid, 'step.recovered', 'An interrupted idempotent step was requeued.', ${db.json({ toolId: row.tool_id, attempts: row.attempts })})`;
      requeued += 1;
    } else {
      await db`UPDATE task_steps SET status = 'failed', lease_owner = NULL, lease_expires_at = NULL, error_code = 'interrupted_ambiguous', finished_at = now() WHERE id = ${row.id}::uuid AND status = 'running'`;
      await db`UPDATE tasks SET status = 'failed', worker_id = NULL, pause_reason = 'A non-idempotent or exhausted step was interrupted. Review its outcome before any manual retry.', updated_at = now() WHERE id = ${row.task_id}::uuid AND status <> 'cancelled'`;
      await db`INSERT INTO task_step_events (workspace_id, task_id, step_id, event_type, message, metadata)
        VALUES (${row.workspace_id}::uuid, ${row.task_id}::uuid, ${row.id}::uuid, 'step.interrupted', 'The step outcome is ambiguous after worker interruption; it was not automatically replayed.', ${db.json({ toolId: row.tool_id, attempts: row.attempts })})`;
      failed += 1;
    }
  }
  return { requeued, failed };
}

async function claimStep(db: Database, workerId: string): Promise<ClaimedStep | null> {
  return db.begin(async tx => {
    const [row] = await tx`
      SELECT s.id, s.task_id, t.workspace_id, t.user_id, s.title, s.description,
             s.tool_id, s.tool_input, s.risk_level, s.requires_approval,
             s.action_hash, s.attempts, s.max_attempts
      FROM task_steps s
      JOIN tasks t ON t.id = s.task_id
      WHERE t.status IN ('queued', 'running')
        AND t.cancel_requested_at IS NULL
        AND t.pause_requested_at IS NULL
        AND s.tool_id IS NOT NULL
        AND s.status IN ('pending', 'approved')
        AND (s.lease_expires_at IS NULL OR s.lease_expires_at < now())
        AND NOT EXISTS (
          SELECT 1
          FROM unnest(s.depends_on) AS dependency(step_order)
          JOIN task_steps prerequisite
            ON prerequisite.task_id = s.task_id AND prerequisite.step_order = dependency.step_order
          WHERE prerequisite.status <> 'completed'
        )
        AND (
          s.requires_approval = false OR EXISTS (
            SELECT 1 FROM approvals a
            WHERE a.step_id = s.id AND a.decision = 'approved' AND a.action_hash = s.action_hash AND a.expires_at > now()
          )
        )
      ORDER BY t.created_at ASC, s.step_order ASC
      LIMIT 1
      FOR UPDATE OF s, t SKIP LOCKED
    `;
    if (!row) return null;
    const step = row as Omit<ClaimedStep, "lease_owner">;
    const [claimed] = await tx`
      UPDATE task_steps
      SET status = 'running', attempts = attempts + 1, started_at = COALESCE(started_at, now()),
          lease_owner = ${workerId}, lease_expires_at = now() + (${LEASE_SECONDS} * interval '1 second')
      WHERE id = ${step.id}::uuid
      RETURNING attempts
    `;
    await tx`UPDATE tasks SET status = 'running', worker_id = ${workerId}, updated_at = now() WHERE id = ${step.task_id}::uuid`;
    await tx`INSERT INTO task_step_events (workspace_id, task_id, step_id, event_type, message, metadata)
      VALUES (${step.workspace_id}::uuid, ${step.task_id}::uuid, ${step.id}::uuid, 'step.started', 'KAAL started an authorized tool step.', ${tx.json({ toolId: step.tool_id, workerId })})`;
    return { ...step, attempts: Number((claimed as { attempts: number }).attempts), lease_owner: workerId } as ClaimedStep;
  });
}

async function settleTask(db: Database, taskId: string): Promise<void> {
  const [task] = await db`SELECT workspace_id, cancel_requested_at, pause_requested_at FROM tasks WHERE id = ${taskId}::uuid`;
  if (!task) return;
  const workspaceId = String((task as { workspace_id: string }).workspace_id);
  const cancelRequested = Boolean((task as { cancel_requested_at: string | null }).cancel_requested_at);
  const pauseRequested = Boolean((task as { pause_requested_at: string | null }).pause_requested_at);

  if (cancelRequested) {
    await db`UPDATE task_steps SET status = 'cancelled', lease_owner = NULL, lease_expires_at = NULL WHERE task_id = ${taskId}::uuid AND status IN ('pending','approved','awaiting_approval','manual_required')`;
    await db`UPDATE tasks SET status = 'cancelled', worker_id = NULL, pause_reason = 'Task cancelled by the owner.', updated_at = now() WHERE id = ${taskId}::uuid`;
    await db`INSERT INTO task_step_events (workspace_id, task_id, step_id, event_type, message) SELECT ${workspaceId}::uuid, ${taskId}::uuid, s.id, 'task.cancelled', 'Task cancellation was completed.' FROM task_steps s WHERE s.task_id = ${taskId}::uuid ORDER BY s.step_order LIMIT 1`;
    return;
  }
  if (pauseRequested) {
    await db`UPDATE tasks SET status = 'paused', worker_id = NULL, updated_at = now() WHERE id = ${taskId}::uuid`;
    return;
  }

  const counts = await db`
    SELECT
      count(*) FILTER (WHERE status IN ('pending','approved','running') AND tool_id IS NOT NULL)::int AS executable,
      count(*) FILTER (WHERE status = 'failed')::int AS failed,
      count(*) FILTER (WHERE status IN ('manual_required','blocked'))::int AS manual,
      count(*) FILTER (WHERE status IN ('awaiting_approval'))::int AS approvals
    FROM task_steps WHERE task_id = ${taskId}::uuid
  `;
  const c = counts[0] as { executable: number; failed: number; manual: number; approvals: number };
  if (c.failed > 0) {
    await db`UPDATE tasks SET status = 'failed', worker_id = NULL, pause_reason = 'One or more execution steps failed. Inspect the task events before retrying.', updated_at = now() WHERE id = ${taskId}::uuid`;
  } else if (c.approvals > 0) {
    await db`UPDATE tasks SET status = 'awaiting_approval', worker_id = NULL, updated_at = now() WHERE id = ${taskId}::uuid`;
  } else if (c.executable > 0) {
    await db`UPDATE tasks SET status = 'queued', worker_id = NULL, updated_at = now() WHERE id = ${taskId}::uuid`;
  } else if (c.manual > 0) {
    await db`UPDATE tasks SET status = 'paused', worker_id = NULL, pause_reason = 'Executable steps finished. Remaining steps require a manual capability or integration not enabled in this release.', updated_at = now() WHERE id = ${taskId}::uuid`;
  } else {
    await db.begin(async tx => {
      const [currentTask] = await tx`SELECT status, cancel_requested_at, pause_requested_at FROM tasks WHERE id = ${taskId}::uuid FOR UPDATE`;
      if (!currentTask) return;
      const current = currentTask as { status: string; cancel_requested_at: string | null; pause_requested_at: string | null };
      if (["completed", "failed", "cancelled", "expired"].includes(current.status) || current.cancel_requested_at || current.pause_requested_at) return;

      // Recheck while holding the task lock so another worker cannot claim a
      // new step between the earlier settlement counts and this completion.
      const [latestCounts] = await tx`
        SELECT
          count(*) FILTER (WHERE status IN ('pending','approved','running') AND tool_id IS NOT NULL)::int AS executable,
          count(*) FILTER (WHERE status = 'failed')::int AS failed,
          count(*) FILTER (WHERE status IN ('manual_required','blocked'))::int AS manual,
          count(*) FILTER (WHERE status = 'awaiting_approval')::int AS approvals
        FROM task_steps WHERE task_id = ${taskId}::uuid
      `;
      const latest = latestCounts as { executable: number; failed: number; manual: number; approvals: number };
      if (Number(latest.executable) || Number(latest.failed) || Number(latest.manual) || Number(latest.approvals)) return;

      const rows = await tx`
        SELECT id, step_order, title, tool_id, output
        FROM task_steps
        WHERE task_id = ${taskId}::uuid AND status = 'completed' AND tool_id IS NOT NULL
        ORDER BY step_order
      `;
      if (!rows.length) {
        await tx`UPDATE tasks SET status = 'failed', worker_id = NULL, pause_reason = 'No successful tool execution evidence was available to support completion.', updated_at = now() WHERE id = ${taskId}::uuid`;
        return;
      }
      const evidence = rows.map(raw => {
        const row = raw as { id: string; step_order: number; title: string; tool_id: string; output: unknown };
        return { step_order: Number(row.step_order), title: row.title, tool_id: row.tool_id, output: row.output };
      });
      const result = buildTaskCompletionResult(evidence);
      const updated = await tx`
        UPDATE tasks
        SET status = 'completed', result = ${tx.json(safeJson(result))}, worker_id = NULL,
            pause_reason = NULL, completed_at = now(), updated_at = now()
        WHERE id = ${taskId}::uuid AND status <> 'completed'
        RETURNING id
      `;
      if (updated.length) {
        const firstStep = rows[0] as { id: string };
        await tx`INSERT INTO task_step_events (workspace_id, task_id, step_id, event_type, message, metadata)
          VALUES (${workspaceId}::uuid, ${taskId}::uuid, ${firstStep.id}::uuid, 'task.completed', ${result.summary}, ${tx.json(safeJson(result.verification))})`;
      }
    });
  }
}


export async function expirePendingApprovals(db: Database): Promise<number> {
  const expired = await db`
    UPDATE approvals SET decision = 'expired'
    WHERE decision = 'pending' AND expires_at <= now()
    RETURNING id, workspace_id, task_id, step_id
  `;
  for (const raw of expired) {
    const row = raw as { id: string; workspace_id: string; task_id: string; step_id: string };
    await db`UPDATE task_steps SET status = 'blocked', error_code = 'approval_expired', finished_at = now()
      WHERE id = ${row.step_id}::uuid AND status = 'awaiting_approval'`;
    await db`UPDATE tasks SET status = 'paused', pause_reason = 'An approval request expired. Create a new plan to propose the action again.', updated_at = now()
      WHERE id = ${row.task_id}::uuid AND status = 'awaiting_approval'`;
    await db`INSERT INTO task_step_events (workspace_id, task_id, step_id, event_type, message)
      VALUES (${row.workspace_id}::uuid, ${row.task_id}::uuid, ${row.step_id}::uuid, 'approval.expired', 'An approval request expired before a decision was recorded.')`;
  }
  return expired.length;
}

export async function runNextTaskStep(db: Database, workerId: string, config: AppConfig): Promise<boolean> {
  const claimed = await claimStep(db, workerId);
  if (!claimed) {
    const pendingControl = await db`
      SELECT id FROM tasks
      WHERE (cancel_requested_at IS NOT NULL OR pause_requested_at IS NOT NULL)
        AND status IN ('queued','running')
      ORDER BY updated_at ASC LIMIT 1
    `;
    if (pendingControl.length) {
      await settleTask(db, String((pendingControl[0] as { id: string }).id));
      return true;
    }
    const dormant = await db`
      SELECT t.id FROM tasks t
      WHERE t.status IN ('queued','running')
        AND t.cancel_requested_at IS NULL AND t.pause_requested_at IS NULL
        AND NOT EXISTS (SELECT 1 FROM task_steps s WHERE s.task_id = t.id AND s.status = 'running')
        AND EXISTS (SELECT 1 FROM task_steps s WHERE s.task_id = t.id AND s.status IN ('pending','approved') AND s.tool_id IS NOT NULL)
        AND NOT EXISTS (
          SELECT 1 FROM task_steps s
          WHERE s.task_id = t.id AND s.status IN ('pending','approved') AND s.tool_id IS NOT NULL
            AND NOT EXISTS (
              SELECT 1 FROM unnest(s.depends_on) AS dependency(step_order)
              JOIN task_steps prerequisite ON prerequisite.task_id = s.task_id AND prerequisite.step_order = dependency.step_order
              WHERE prerequisite.status <> 'completed'
            )
        )
      ORDER BY t.created_at ASC LIMIT 1
    `;
    if (dormant.length) {
      const taskId = String((dormant[0] as { id: string }).id);
      const unresolved = await db`UPDATE task_steps SET status = 'blocked', error_code = 'dependency_not_completed', finished_at = now()
        WHERE task_id = ${taskId}::uuid AND status IN ('pending','approved') AND tool_id IS NOT NULL RETURNING id`;
      const [task] = await db`SELECT workspace_id FROM tasks WHERE id = ${taskId}::uuid`;
      for (const row of unresolved) {
        await db`INSERT INTO task_step_events (workspace_id, task_id, step_id, event_type, message)
          VALUES (${(task as { workspace_id: string }).workspace_id}::uuid, ${taskId}::uuid, ${(row as { id: string }).id}::uuid, 'step.blocked', 'Step dependencies cannot be satisfied automatically.')`;
      }
      await settleTask(db, taskId);
      return true;
    }
    return false;
  }

  const tool = getTool(claimed.tool_id);
  if (!tool) {
    await db`UPDATE task_steps SET status = 'failed', error_code = 'tool_unavailable', lease_owner = NULL, lease_expires_at = NULL, finished_at = now() WHERE id = ${claimed.id}::uuid`;
    await db`INSERT INTO task_step_events (workspace_id, task_id, step_id, event_type, message) VALUES (${claimed.workspace_id}::uuid, ${claimed.task_id}::uuid, ${claimed.id}::uuid, 'step.failed', 'The referenced tool is not registered in this API version.')`;
    await settleTask(db, claimed.task_id);
    return true;
  }

  const policy = evaluateCapability({
    capability: tool.capability,
    environment: tool.environment,
    risk: claimed.risk_level,
    grantedCapabilities: WORKSPACE_GRANTS,
    policyMode: POLICY_MODE,
    requiresExplicitApproval: tool.requiresApproval
  });
  if (!policy.allowed || (policy.approvalRequired && !claimed.requires_approval)) {
    await db`UPDATE task_steps SET status = 'blocked', error_code = 'policy_denied', lease_owner = NULL, lease_expires_at = NULL, finished_at = now() WHERE id = ${claimed.id}::uuid`;
    const reason = !policy.allowed ? policy.reason : "The tool requires owner approval but the persisted step is not marked approval-gated.";
    await db`INSERT INTO task_step_events (workspace_id, task_id, step_id, event_type, message, metadata)
      VALUES (${claimed.workspace_id}::uuid, ${claimed.task_id}::uuid, ${claimed.id}::uuid, 'step.blocked', ${reason}, ${db.json({ capability: tool.capability })})`;
    await settleTask(db, claimed.task_id);
    return true;
  }

  try {
    const input = tool.inputSchema.parse(claimed.tool_input ?? {}) as Record<string, unknown>;
    const output = await tool.execute({ db, config, workspaceId: claimed.workspace_id, userId: claimed.user_id }, input);
    await db.begin(async tx => {
      await tx`UPDATE task_steps SET status = 'completed', output = ${tx.json(safeJson(output))}, checkpoint = ${tx.json({ completed: true, toolId: tool.id, completedAt: new Date().toISOString() })}, lease_owner = NULL, lease_expires_at = NULL, finished_at = now(), error_code = NULL WHERE id = ${claimed.id}::uuid AND lease_owner = ${workerId}`;
      await tx`INSERT INTO task_step_events (workspace_id, task_id, step_id, event_type, message, metadata)
        VALUES (${claimed.workspace_id}::uuid, ${claimed.task_id}::uuid, ${claimed.id}::uuid, 'step.completed', 'KAAL completed the tool step.', ${tx.json(safeJson({ toolId: tool.id, output }))})`;
      await tx`UPDATE tasks SET last_checkpoint = ${tx.json({ lastCompletedStepId: claimed.id, toolId: tool.id, checkpointedAt: new Date().toISOString() })}, updated_at = now() WHERE id = ${claimed.task_id}::uuid`;
    });
  } catch (error) {
    const message = error instanceof Error ? error.message.slice(0, 400) : "Tool execution failed.";
    const canRetry = tool.idempotent && claimed.attempts < claimed.max_attempts;
    await db`UPDATE task_steps SET status = ${canRetry ? "pending" : "failed"}, error_code = 'tool_execution_failed', lease_owner = NULL, lease_expires_at = NULL, finished_at = ${canRetry ? null : new Date().toISOString()} WHERE id = ${claimed.id}::uuid AND lease_owner = ${workerId}`;
    await db`INSERT INTO task_step_events (workspace_id, task_id, step_id, event_type, message, metadata)
      VALUES (${claimed.workspace_id}::uuid, ${claimed.task_id}::uuid, ${claimed.id}::uuid, ${canRetry ? "step.retry_scheduled" : "step.failed"}, ${message}, ${db.json({ toolId: tool.id, attempt: claimed.attempts, canRetry })})`;
  }

  await settleTask(db, claimed.task_id);
  return true;
}

export async function pauseTask(db: Database, workspaceId: string, taskId: string): Promise<boolean> {
  const rows = await db`
    UPDATE tasks SET
      status = CASE WHEN status = 'running' THEN status ELSE 'paused' END,
      pause_requested_at = CASE WHEN status = 'running' THEN now() ELSE NULL END,
      updated_at = now()
    WHERE id = ${taskId}::uuid AND workspace_id = ${workspaceId}::uuid AND status IN ('queued','running')
    RETURNING id
  `;
  return rows.length > 0;
}

export async function resumeTask(db: Database, workspaceId: string, taskId: string): Promise<"resumed" | "approvals_pending" | "not_resumable"> {
  return db.begin(async tx => {
    const [task] = await tx`SELECT id, status FROM tasks WHERE id = ${taskId}::uuid AND workspace_id = ${workspaceId}::uuid FOR UPDATE`;
    if (!task || !["paused", "queued"].includes(String((task as { status: string }).status))) return "not_resumable";
    const [pending] = await tx`SELECT count(*)::int AS total FROM approvals WHERE task_id = ${taskId}::uuid AND decision = 'pending' AND expires_at > now()`;
    if (Number((pending as { total: number }).total) > 0) return "approvals_pending";
    const [steps] = await tx`SELECT count(*)::int AS total FROM task_steps WHERE task_id = ${taskId}::uuid AND status IN ('pending','approved') AND tool_id IS NOT NULL`;
    if (Number((steps as { total: number }).total) === 0) return "not_resumable";
    await tx`UPDATE tasks SET status = 'queued', pause_requested_at = NULL, cancel_requested_at = NULL, pause_reason = NULL, updated_at = now() WHERE id = ${taskId}::uuid`;
    await tx`INSERT INTO task_step_events (workspace_id, task_id, step_id, event_type, message) SELECT ${workspaceId}::uuid, ${taskId}::uuid, s.id, 'task.resumed', 'Owner resumed the task.' FROM task_steps s WHERE s.task_id = ${taskId}::uuid ORDER BY s.step_order LIMIT 1`;
    return "resumed";
  });
}

export async function cancelTask(db: Database, workspaceId: string, taskId: string): Promise<boolean> {
  const rows = await db.begin(async tx => {
    const [task] = await tx`SELECT id, status FROM tasks WHERE id = ${taskId}::uuid AND workspace_id = ${workspaceId}::uuid FOR UPDATE`;
    if (!task || ["completed", "failed", "cancelled", "expired"].includes(String((task as { status: string }).status))) return [];
    const status = String((task as { status: string }).status);
    await tx`UPDATE tasks SET cancel_requested_at = now(), status = ${status === "running" ? "running" : "cancelled"}, updated_at = now() WHERE id = ${taskId}::uuid`;
    if (status !== "running") await tx`UPDATE task_steps SET status = 'cancelled' WHERE task_id = ${taskId}::uuid AND status IN ('pending','approved','awaiting_approval','manual_required')`;
    return [task];
  });
  return rows.length > 0;
}

export async function retryTask(db: Database, workspaceId: string, taskId: string): Promise<"queued" | "unsafe" | "not_found"> {
  return db.begin(async tx => {
    const [task] = await tx`SELECT id, status FROM tasks WHERE id = ${taskId}::uuid AND workspace_id = ${workspaceId}::uuid FOR UPDATE`;
    if (!task || String((task as { status: string }).status) !== "failed") return "not_found";
    const failed = await tx`SELECT id, tool_id, attempts, max_attempts FROM task_steps WHERE task_id = ${taskId}::uuid AND status = 'failed' FOR UPDATE`;
    if (!failed.length || failed.some(row => !canReplayStep(String((row as { tool_id: string }).tool_id), Number((row as { attempts: number }).attempts), Number((row as { max_attempts: number }).max_attempts)))) return "unsafe";
    await tx`UPDATE task_steps SET status = 'pending', error_code = NULL, finished_at = NULL WHERE task_id = ${taskId}::uuid AND status = 'failed'`;
    await tx`UPDATE tasks SET status = 'queued', cancel_requested_at = NULL, pause_requested_at = NULL, pause_reason = NULL, updated_at = now() WHERE id = ${taskId}::uuid`;
    return "queued";
  });
}

export async function getTaskEvents(db: Database, workspaceId: string, taskId: string) {
  return db`
    SELECT e.id, e.step_id, e.event_type, e.message, e.metadata, e.created_at
    FROM task_step_events e JOIN tasks t ON t.id = e.task_id
    WHERE e.task_id = ${taskId}::uuid AND e.workspace_id = ${workspaceId}::uuid AND t.workspace_id = ${workspaceId}::uuid
    ORDER BY e.created_at ASC LIMIT 500
  `;
}
