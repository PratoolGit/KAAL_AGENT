import { randomUUID } from "node:crypto";
import Fastify, { type FastifyInstance } from "fastify";
import cors from "@fastify/cors";
import helmet from "@fastify/helmet";
import rateLimit from "@fastify/rate-limit";
import { z } from "zod";
import type { AppConfig } from "./config.js";
import type { Database } from "./db.js";
import { checkDatabase } from "./db.js";
import { makeApiAuth, randomToken, requirePrincipal, sha256 } from "./security.js";
import { completeChat } from "./ai/router.js";
import { buildChatSystemPrompt } from "./agent/prompts.js";
import { createTaskPlan } from "./agent/planner.js";
import { createMemory, listMemories, searchMemories } from "./memory/service.js";
import { extractInboundTextEvents, verifyMetaSignature } from "./whatsapp/signature.js";
import { cancelTask, getTaskEvents, pauseTask, resumeTask, retryTask } from "./execution/engine.js";
import { createGoogleAuthorizationUrl, completeGoogleOAuth, discardGoogleOAuthState, disconnectGoogle, getGoogleConnectionStatus, googleCallbackRedirect } from "./integrations/google/service.js";
import { encryptSecret, decryptSecret } from "./integrations/google/crypto.js";
import { CLOUD_DATABASE_PROVIDERS, probeCloudDatabaseConnection } from "./integrations/cloud-databases.js";
import { searchGoogleDriveFiles } from "./integrations/google/drive.js";
import { getOwnedCloudDatabaseConnection, listCloudDatabaseDatasets, validateCloudDatabaseDataset, previewGrantedCloudDatabaseDataset, listAccessibleCloudDatabaseDatasets } from "./integrations/cloud-database-access.js";
import type { DiscoveredDataset } from "./integrations/database-explorer.js";

const ChatInput = z.object({ message: z.string().trim().min(1).max(12000), conversationId: z.string().uuid().optional(), providerId: z.string().max(80).optional() });
const PlanInput = z.object({ objective: z.string().trim().min(5).max(6000), providerId: z.string().max(80).optional() });
const MemoryInput = z.object({ category: z.enum(["profile", "conversational", "project", "task", "knowledge", "routine", "temporary"]), content: z.string().trim().min(1).max(12000), importance: z.number().int().min(1).max(5).default(3), expiresAt: z.string().datetime().nullable().optional() });
const WhatsAppContactInput = z.object({ waId: z.string().regex(/^\+?[0-9]{8,15}$/), label: z.string().max(120).optional() });
const CloudDatabaseConnectionInput = z.object({
  providerId: z.enum(["mongodb_atlas", "supabase", "neon", "railway", "render", "aws_rds_postgres", "azure_postgres", "cockroachdb", "aiven_postgres", "postgresql_custom"]),
  name: z.string().trim().min(1).max(100),
  connectionString: z.string().trim().min(16).max(2048)
}).strict();
const ApprovalDecisionInput = z.object({ decision: z.enum(["approved", "rejected"]), actionHash: z.string().length(64) });
const allowedDeviceCapabilities = new Set(["file.list", "file.read", "file.write", "browser.navigate", "browser.extract", "device.status", "app.launch"]);
const PairingCreateInput = z.object({ capabilities: z.array(z.string()).max(20).default(["device.status"]) });
const PairingCompleteInput = z.object({ code: z.string().min(8).max(32), name: z.string().trim().min(1).max(100), platform: z.enum(["windows", "android", "other"]) });

interface AppDependencies { config: AppConfig; db: Database }

function errorResponse(code: string, message: string) {
  return { success: false, error: { code, message } };
}

function cloudConnectionAad(workspaceId: string, connectionId: string): string {
  return `kaal:${workspaceId}:cloud-database:${connectionId}:uri:v1`;
}

async function getOrCreateConversation(db: Database, input: { workspaceId: string; userId: string; conversationId?: string; source?: string; externalThreadId?: string }) {
  if (input.conversationId) {
    const [row] = await db`
      SELECT id FROM conversations WHERE id = ${input.conversationId}::uuid AND workspace_id = ${input.workspaceId}::uuid AND user_id = ${input.userId}::uuid
    `;
    if (!row) throw new Error("Conversation was not found in this workspace.");
    return String((row as { id: string }).id);
  }
  if (input.externalThreadId) {
    const [row] = await db`
      INSERT INTO conversations (workspace_id, user_id, title, source, external_thread_id)
      VALUES (${input.workspaceId}::uuid, ${input.userId}::uuid, 'WhatsApp conversation', ${input.source ?? "whatsapp"}, ${input.externalThreadId})
      ON CONFLICT (workspace_id, source, external_thread_id) WHERE external_thread_id IS NOT NULL
      DO UPDATE SET updated_at = now()
      RETURNING id
    `;
    return String((row as { id: string }).id);
  }
  const [row] = await db`
    INSERT INTO conversations (workspace_id, user_id, title, source)
    VALUES (${input.workspaceId}::uuid, ${input.userId}::uuid, 'New conversation', ${input.source ?? "web"})
    RETURNING id
  `;
  return String((row as { id: string }).id);
}

export function buildServer({ config, db }: AppDependencies): FastifyInstance {
  const app = Fastify({
    logger: { level: config.nodeEnv === "production" ? "info" : "debug", redact: ["req.headers.authorization", "req.headers.cookie", "res.headers.set-cookie"] },
    bodyLimit: 2 * 1024 * 1024,
    requestIdHeader: "x-request-id",
    genReqId: () => randomToken(12)
  });

  app.removeContentTypeParser("application/json");
  app.addContentTypeParser("application/json", { parseAs: "buffer" }, (request, body, done) => {
    request.rawBody = body as Buffer;
    try { done(null, JSON.parse((body as Buffer).toString("utf8"))); }
    catch (error) { done(error as Error); }
  });

  void app.register(cors, { origin: config.allowedOrigins, credentials: false, methods: ["GET", "POST", "PATCH", "DELETE", "OPTIONS"] });
  void app.register(helmet, { contentSecurityPolicy: false });
  void app.register(rateLimit, { max: 120, timeWindow: "1 minute", keyGenerator: (request) => request.ip });

  app.get("/health/live", async () => ({ success: true, status: "alive", service: "kaal-api" }));
  app.get("/health/ready", async (_request, reply) => {
    try { await checkDatabase(db); return { success: true, status: "ready", dependencies: { database: "ready" } }; }
    catch { return reply.code(503).send(errorResponse("not_ready", "The database is not ready.")); }
  });

  app.get("/oauth/google/callback", async (request, reply) => {
    const query = request.query as { code?: string; state?: string; error?: string };
    try {
      if (query.error) {
        if (query.state) await discardGoogleOAuthState(db, query.state);
        return reply.redirect(googleCallbackRedirect(config, "error"), 302);
      }
      if (!query.code || !query.state) return reply.redirect(googleCallbackRedirect(config, "error"), 302);
      await completeGoogleOAuth(db, config, query.state, query.code);
      return reply.redirect(googleCallbackRedirect(config, "connected"), 302);
    } catch {
      // Do not log authorization codes, tokens, callback query strings, or provider payloads.
      request.log.warn("Google OAuth callback did not complete.");
      return reply.redirect(googleCallbackRedirect(config, "error"), 302);
    }
  });

  app.get("/webhooks/whatsapp", async (request, reply) => {
    const query = request.query as Record<string, string | undefined>;
    if (query["hub.mode"] === "subscribe" && query["hub.verify_token"] && query["hub.verify_token"] === config.whatsapp.verifyToken && config.whatsapp.verifyToken) {
      return reply.type("text/plain").send(query["hub.challenge"] ?? "");
    }
    return reply.code(403).send(errorResponse("webhook_verification_failed", "WhatsApp webhook verification failed."));
  });

  app.post("/webhooks/whatsapp", async (request, reply) => {
    const signatureHeader = request.headers["x-hub-signature-256"];
    const signature = Array.isArray(signatureHeader) ? signatureHeader[0] : signatureHeader;
    if (!config.whatsapp.appSecret || !verifyMetaSignature(request.rawBody ?? Buffer.alloc(0), signature, config.whatsapp.appSecret)) {
      return reply.code(401).send(errorResponse("invalid_webhook_signature", "Webhook signature is missing or invalid."));
    }
    const events = extractInboundTextEvents(request.body);
    for (const event of events) {
      await db`
        INSERT INTO whatsapp_inbox (wa_id, provider_message_id, message_text)
        VALUES (${event.from}, ${event.id}, ${event.text})
        ON CONFLICT (provider_message_id) DO NOTHING
      `;
    }
    return reply.code(200).send({ success: true, received: events.length });
  });

  app.post("/device-pairing/complete", async (request, reply) => {
    const parsed = PairingCompleteInput.safeParse(request.body);
    if (!parsed.success) return reply.code(400).send(errorResponse("invalid_pairing_request", "Device pairing details are invalid."));
    const codeHash = sha256(parsed.data.code.toUpperCase());
    const deviceToken = randomToken(36);
    const created = await db.begin(async (tx) => {
      const [pairing] = await tx`
        SELECT id, workspace_id, granted_capabilities FROM device_pairing_codes
        WHERE code_hash = ${codeHash} AND consumed_at IS NULL AND expires_at > now()
        FOR UPDATE
      `;
      if (!pairing) return null;
      const [device] = await tx`
        INSERT INTO devices (workspace_id, name, platform, token_hash, granted_capabilities)
        VALUES (${(pairing as { workspace_id: string }).workspace_id}::uuid, ${parsed.data.name}, ${parsed.data.platform}, ${sha256(deviceToken)}, ${(pairing as { granted_capabilities: string[] }).granted_capabilities})
        RETURNING id
      `;
      await tx`UPDATE device_pairing_codes SET consumed_at = now() WHERE id = ${(pairing as { id: string }).id}::uuid`;
      return { id: String((device as { id: string }).id), workspaceId: String((pairing as { workspace_id: string }).workspace_id), capabilities: (pairing as { granted_capabilities: string[] }).granted_capabilities };
    });
    if (!created) return reply.code(400).send(errorResponse("pairing_code_invalid", "Pairing code is invalid, expired, or already used."));
    return reply.code(201).send({ success: true, data: { deviceId: created.id, deviceToken, capabilities: created.capabilities, message: "Store this device token securely. It is shown only once." } });
  });

  app.post("/device/heartbeat", async (request, reply) => {
    const authorization = request.headers.authorization ?? "";
    const token = authorization.startsWith("Bearer ") ? authorization.slice(7) : "";
    if (!token) return reply.code(401).send(errorResponse("unauthorized", "Device token required."));
    const [device] = await db`
      UPDATE devices SET status = 'online', last_seen_at = now()
      WHERE token_hash = ${sha256(token)} AND status <> 'revoked'
      RETURNING id, granted_capabilities
    `;
    if (!device) return reply.code(401).send(errorResponse("device_revoked", "Device token is invalid or revoked."));
    return { success: true, data: { deviceId: String((device as { id: string }).id), capabilities: (device as { granted_capabilities: string[] }).granted_capabilities } };
  });

  app.register(async (api) => {
    api.addHook("preHandler", makeApiAuth(config));

    api.get("/status", async () => ({
      success: true,
      data: {
        identity: { name: "KAAL", type: "personal_assistant", version: "0.1.0-alpha" },
        routingMode: config.routingMode,
        providers: config.providers.map((provider) => ({ id: provider.id, name: provider.name, model: provider.model, capabilities: provider.capabilities, enabled: provider.enabled, configured: Boolean(provider.apiKey) })),
        capabilities: { chat: true, longTermMemory: true, taskPlanning: true, approvals: true, whatsappBusiness: Boolean(config.whatsapp.accessToken && config.whatsapp.phoneNumberId), cloudBrowser: false, windowsCompanion: "pairing_protocol", androidClient: false }
      }
    }));

    api.post("/chat", async (request, reply) => {
      const parsed = ChatInput.safeParse(request.body);
      if (!parsed.success) return reply.code(400).send(errorResponse("invalid_chat_request", "Message must contain 1–12,000 characters."));
      const principal = requirePrincipal(request);
      let conversationId: string;
      try {
        conversationId = await getOrCreateConversation(db, { workspaceId: principal.workspaceId, userId: principal.userId, ...(parsed.data.conversationId ? { conversationId: parsed.data.conversationId } : {}) });
      } catch {
        return reply.code(404).send(errorResponse("conversation_not_found", "That conversation is not available in this workspace."));
      }
      await db`INSERT INTO messages (conversation_id, role, content) VALUES (${conversationId}::uuid, 'user', ${parsed.data.message})`;
      await db`UPDATE conversations SET updated_at = now(), title = CASE WHEN title = 'New conversation' THEN ${parsed.data.message.slice(0, 64)} ELSE title END WHERE id = ${conversationId}::uuid`;
      const [history, memories] = await Promise.all([
        db`SELECT role, content FROM messages WHERE conversation_id = ${conversationId}::uuid ORDER BY created_at DESC LIMIT 16`,
        searchMemories(db, principal.workspaceId, parsed.data.message, 6)
      ]);
      try {
        const response = await completeChat(config.providers, [
          { role: "system", content: buildChatSystemPrompt(memories) },
          ...history.reverse().map((row) => ({ role: (row as { role: "user" | "assistant" }).role, content: String((row as { content: string }).content) }))
        ], {
          ...(parsed.data.providerId ? { providerOverride: parsed.data.providerId } : {}),
          timeoutMs: config.modelTimeoutMs,
          maxTokens: config.maxModelTokens
        });
        await db.begin(async (tx) => {
          await tx`INSERT INTO messages (conversation_id, role, content, metadata) VALUES (${conversationId}::uuid, 'assistant', ${response.content}, ${tx.json({ providerId: response.providerId, model: response.model })})`;
          await tx`INSERT INTO provider_usage (workspace_id, conversation_id, provider_id, model, input_tokens, output_tokens, latency_ms, fallback_used)
            VALUES (${principal.workspaceId}::uuid, ${conversationId}::uuid, ${response.providerId}, ${response.model}, ${response.inputTokens ?? null}, ${response.outputTokens ?? null}, ${response.latencyMs}, ${response.fallbackUsed})`;
        });
        return {
          success: true,
          data: {
            conversationId,
            message: response.content,
            provider: { id: response.providerId, name: response.providerName, model: response.model, fallbackUsed: response.fallbackUsed },
            memoryContextUsed: memories.length
          }
        };
      } catch (error) {
        request.log.error({ err: error, conversationId }, "KAAL chat generation failed");
        return reply.code(503).send(errorResponse("model_unavailable", "KAAL could not reach a configured AI provider. Your message is saved; check provider keys and service availability."));
      }
    });

    api.get("/conversations", async (request) => {
      const principal = requirePrincipal(request);
      const rows = await db`SELECT id, title, source, created_at, updated_at FROM conversations WHERE workspace_id = ${principal.workspaceId}::uuid AND user_id = ${principal.userId}::uuid ORDER BY updated_at DESC LIMIT 50`;
      return { success: true, data: rows };
    });

    api.get("/conversations/:id/messages", async (request, reply) => {
      const principal = requirePrincipal(request);
      const { id } = request.params as { id: string };
      const [conversation] = await db`SELECT id FROM conversations WHERE id = ${id}::uuid AND workspace_id = ${principal.workspaceId}::uuid AND user_id = ${principal.userId}::uuid`;
      if (!conversation) return reply.code(404).send(errorResponse("conversation_not_found", "Conversation not found."));
      const rows = await db`SELECT id, role, content, metadata, created_at FROM messages WHERE conversation_id = ${id}::uuid ORDER BY created_at ASC LIMIT 500`;
      return { success: true, data: rows };
    });

    api.post("/agent/plan", async (request, reply) => {
      const parsed = PlanInput.safeParse(request.body);
      if (!parsed.success) return reply.code(400).send(errorResponse("invalid_plan_request", "Objective must contain 5–6,000 characters."));
      const principal = requirePrincipal(request);
      try {
        const created = await createTaskPlan(db, config, { workspaceId: principal.workspaceId, userId: principal.userId, objective: parsed.data.objective, ...(parsed.data.providerId ? { providerOverride: parsed.data.providerId } : {}) });
        return reply.code(201).send({ success: true, data: created });
      } catch (error) {
        request.log.error({ err: error }, "Task planning failed");
        return reply.code(503).send(errorResponse("planning_unavailable", "KAAL could not prepare the plan. Check provider configuration and try again."));
      }
    });

    api.get("/tasks", async (request) => {
      const principal = requirePrincipal(request);
      const rows = await db`SELECT id, objective, status, plan, pause_reason, created_at, updated_at FROM tasks WHERE workspace_id = ${principal.workspaceId}::uuid ORDER BY created_at DESC LIMIT 100`;
      return { success: true, data: rows };
    });

    api.post("/tasks/:id/run", async (request, reply) => {
      const principal = requirePrincipal(request);
      const parsedId = z.string().uuid().safeParse((request.params as { id: string }).id);
      if (!parsedId.success) return reply.code(400).send(errorResponse("invalid_task_id", "Task identifier is invalid."));
      const result = await resumeTask(db, principal.workspaceId, parsedId.data);
      if (result === "approvals_pending") return reply.code(409).send(errorResponse("approvals_pending", "Resolve all pending approvals before running this task."));
      if (result !== "resumed") return reply.code(409).send(errorResponse("task_not_runnable", "This task has no executable steps ready to run."));
      return { success: true, data: { status: "queued", message: "Task queued for the execution worker." } };
    });

    api.post("/tasks/:id/pause", async (request, reply) => {
      const principal = requirePrincipal(request);
      const parsedId = z.string().uuid().safeParse((request.params as { id: string }).id);
      if (!parsedId.success) return reply.code(400).send(errorResponse("invalid_task_id", "Task identifier is invalid."));
      const paused = await pauseTask(db, principal.workspaceId, parsedId.data);
      if (!paused) return reply.code(409).send(errorResponse("task_not_pausable", "Task is not queued or running."));
      return { success: true, data: { pauseRequested: true } };
    });

    api.post("/tasks/:id/resume", async (request, reply) => {
      const principal = requirePrincipal(request);
      const parsedId = z.string().uuid().safeParse((request.params as { id: string }).id);
      if (!parsedId.success) return reply.code(400).send(errorResponse("invalid_task_id", "Task identifier is invalid."));
      const result = await resumeTask(db, principal.workspaceId, parsedId.data);
      if (result === "approvals_pending") return reply.code(409).send(errorResponse("approvals_pending", "Resolve all pending approvals before resuming this task."));
      if (result !== "resumed") return reply.code(409).send(errorResponse("task_not_resumable", "This task has no resumable executable steps."));
      return { success: true, data: { status: "queued" } };
    });

    api.post("/tasks/:id/cancel", async (request, reply) => {
      const principal = requirePrincipal(request);
      const parsedId = z.string().uuid().safeParse((request.params as { id: string }).id);
      if (!parsedId.success) return reply.code(400).send(errorResponse("invalid_task_id", "Task identifier is invalid."));
      const cancelled = await cancelTask(db, principal.workspaceId, parsedId.data);
      if (!cancelled) return reply.code(404).send(errorResponse("task_not_cancellable", "Task was not found or is already terminal."));
      return { success: true, data: { cancellationRequested: true } };
    });

    api.post("/tasks/:id/retry", async (request, reply) => {
      const principal = requirePrincipal(request);
      const parsedId = z.string().uuid().safeParse((request.params as { id: string }).id);
      if (!parsedId.success) return reply.code(400).send(errorResponse("invalid_task_id", "Task identifier is invalid."));
      const result = await retryTask(db, principal.workspaceId, parsedId.data);
      if (result === "not_found") return reply.code(404).send(errorResponse("task_not_retryable", "Task is not in a retryable failed state."));
      if (result === "unsafe") return reply.code(409).send(errorResponse("retry_not_safe", "The failed step is non-idempotent or has exhausted its retry limit. Review its outcome manually."));
      return { success: true, data: { status: "queued" } };
    });

    api.get("/tasks/:id", async (request, reply) => {
      const principal = requirePrincipal(request);
      const { id } = request.params as { id: string };
      const [task] = await db`SELECT * FROM tasks WHERE id = ${id}::uuid AND workspace_id = ${principal.workspaceId}::uuid`;
      if (!task) return reply.code(404).send(errorResponse("task_not_found", "Task not found."));
      const [steps, approvals] = await Promise.all([
        db`SELECT id, step_order, title, description, status, risk_level, environment, requires_approval, proposed_action, tool_id, tool_input, output, error_code FROM task_steps WHERE task_id = ${id}::uuid ORDER BY step_order`,
        db`SELECT id, step_id, decision, action_hash, requested_at, expires_at, decided_at FROM approvals WHERE task_id = ${id}::uuid ORDER BY requested_at`
      ]);
      return { success: true, data: { ...task, steps, approvals } };
    });

    api.get("/tasks/:id/events", async (request, reply) => {
      const principal = requirePrincipal(request);
      const parsedId = z.string().uuid().safeParse((request.params as { id: string }).id);
      if (!parsedId.success) return reply.code(400).send(errorResponse("invalid_task_id", "Task identifier is invalid."));
      const [task] = await db`SELECT id FROM tasks WHERE id = ${parsedId.data}::uuid AND workspace_id = ${principal.workspaceId}::uuid`;
      if (!task) return reply.code(404).send(errorResponse("task_not_found", "Task not found."));
      return { success: true, data: await getTaskEvents(db, principal.workspaceId, parsedId.data) };
    });

    api.get("/approvals", async (request) => {
      const principal = requirePrincipal(request);
      const rows = await db`
        SELECT a.id, a.task_id, a.step_id, a.action_hash, a.decision, a.requested_at, a.expires_at, s.title, s.description, s.proposed_action, s.risk_level, s.tool_id, s.tool_input
        FROM approvals a JOIN task_steps s ON s.id = a.step_id
        WHERE a.workspace_id = ${principal.workspaceId}::uuid AND a.decision = 'pending' AND a.expires_at > now()
        ORDER BY a.requested_at DESC LIMIT 100
      `;
      return { success: true, data: rows };
    });

    api.post("/approvals/:id/decision", async (request, reply) => {
      const parsed = ApprovalDecisionInput.safeParse(request.body);
      if (!parsed.success) return reply.code(400).send(errorResponse("invalid_approval", "Decision and action hash are required."));
      const principal = requirePrincipal(request);
      const updated = await db.begin(async (tx) => {
        const [approval] = await tx`
          SELECT a.*, s.action_hash AS current_action_hash
          FROM approvals a JOIN task_steps s ON s.id = a.step_id
          WHERE a.id = ${(request.params as { id: string }).id}::uuid AND a.workspace_id = ${principal.workspaceId}::uuid
          FOR UPDATE OF a, s
        `;
        if (!approval || (approval as { decision: string }).decision !== "pending" || new Date(String((approval as { expires_at: string }).expires_at)).getTime() <= Date.now()) return null;
        if ((approval as { action_hash: string }).action_hash !== parsed.data.actionHash || (approval as { current_action_hash: string }).current_action_hash !== parsed.data.actionHash) return "stale" as const;
        await tx`UPDATE approvals SET decision = ${parsed.data.decision}, decided_at = now(), decided_by = ${principal.userId}::uuid WHERE id = ${(approval as { id: string }).id}::uuid`;
        await tx`UPDATE task_steps SET status = ${parsed.data.decision} WHERE id = ${(approval as { step_id: string }).step_id}::uuid`;
        const taskId = (approval as { task_id: string }).task_id;
        if (parsed.data.decision === "rejected") {
          await tx`UPDATE task_steps SET status = 'cancelled' WHERE task_id = ${taskId}::uuid AND status IN ('pending','approved','awaiting_approval','manual_required')`;
          await tx`UPDATE tasks SET status = 'cancelled', cancel_requested_at = now(), pause_reason = 'A proposed action was rejected by the owner.', updated_at = now() WHERE id = ${taskId}::uuid`;
        } else {
          const [remaining] = await tx`SELECT count(*)::int AS total FROM approvals WHERE task_id = ${taskId}::uuid AND decision = 'pending' AND expires_at > now()`;
          const nextStatus = Number((remaining as { total: number }).total) > 0 ? 'awaiting_approval' : 'queued';
          await tx`UPDATE tasks SET status = ${nextStatus}, pause_reason = NULL, updated_at = now() WHERE id = ${taskId}::uuid`;
        }
        await tx`INSERT INTO audit_events (workspace_id, actor_user_id, task_id, action, resource_type, resource_id, metadata)
          VALUES (${principal.workspaceId}::uuid, ${principal.userId}::uuid, ${(approval as { task_id: string }).task_id}::uuid, ${`approval.${parsed.data.decision}`}, 'approval', ${(approval as { id: string }).id}, ${tx.json({ actionHash: parsed.data.actionHash })})`;
        return "ok" as const;
      });
      if (updated === "stale") return reply.code(409).send(errorResponse("approval_action_changed", "The proposed action changed. This approval is no longer valid."));
      if (!updated) return reply.code(404).send(errorResponse("approval_not_pending", "Approval was not found, has expired, or was already decided."));
      return { success: true, data: { decision: parsed.data.decision, executionQueued: parsed.data.decision === "approved", note: parsed.data.decision === "approved" ? "The exact action is approved and its task is queued for the KAAL worker, subject to connector and capability checks." : "The proposed action was rejected." } };
    });

    api.get("/memory", async (request) => {
      const principal = requirePrincipal(request);
      const query = (request.query as { q?: string }).q;
      const data = query ? await searchMemories(db, principal.workspaceId, query) : await listMemories(db, principal.workspaceId);
      return { success: true, data };
    });

    api.post("/memory", async (request, reply) => {
      const parsed = MemoryInput.safeParse(request.body);
      if (!parsed.success) return reply.code(400).send(errorResponse("invalid_memory", "Memory details are invalid."));
      const principal = requirePrincipal(request);
      const memory = await createMemory(db, { workspaceId: principal.workspaceId, userId: principal.userId, category: parsed.data.category, content: parsed.data.content, importance: parsed.data.importance, ...(parsed.data.expiresAt !== undefined ? { expiresAt: parsed.data.expiresAt } : {}) });
      await db`INSERT INTO audit_events (workspace_id, actor_user_id, action, resource_type, resource_id) VALUES (${principal.workspaceId}::uuid, ${principal.userId}::uuid, 'memory.created', 'memory', ${memory.id})`;
      return reply.code(201).send({ success: true, data: memory });
    });

    api.delete("/memory/:id", async (request, reply) => {
      const principal = requirePrincipal(request);
      const id = (request.params as { id: string }).id;
      const rows = await db`DELETE FROM memories WHERE id = ${id}::uuid AND workspace_id = ${principal.workspaceId}::uuid RETURNING id`;
      if (!rows.length) return reply.code(404).send(errorResponse("memory_not_found", "Memory not found."));
      await db`INSERT INTO audit_events (workspace_id, actor_user_id, action, resource_type, resource_id) VALUES (${principal.workspaceId}::uuid, ${principal.userId}::uuid, 'memory.deleted', 'memory', ${id})`;
      return { success: true, data: { deleted: true } };
    });

    api.get("/integrations", async (request) => {
      const principal = requirePrincipal(request);
      const [google, databaseConnections] = await Promise.all([
        getGoogleConnectionStatus(db, config, principal.workspaceId, principal.userId),
        db`SELECT id, name, provider_id, host, database_name, status FROM cloud_database_connections WHERE workspace_id = ${principal.workspaceId}::uuid ORDER BY created_at DESC`
      ]);
      const providerNames = new Map<string, string>(CLOUD_DATABASE_PROVIDERS.map(provider => [provider.id, provider.name]));
      return {
        success: true,
        data: [
          { id: "google_workspace", name: "Google Workspace", type: "oauth", configured: google.configured, status: google.status, note: google.email ? `Connected as ${google.email}` : "Gmail, Calendar and scoped Drive connector" },
          { id: "whatsapp_business", name: "WhatsApp Business", type: "official", configured: Boolean(config.whatsapp.accessToken && config.whatsapp.phoneNumberId && config.whatsapp.appSecret), status: config.whatsapp.accessToken && config.whatsapp.phoneNumberId ? "configured" : "needs_configuration", note: "Meta Cloud API only; inbound webhook events are queued for the worker." },
          ...databaseConnections.map((connection) => ({
            id: `cloud_db:${connection.id}`, name: String(connection.name), type: "database",
            configured: connection.status === "connected", status: String(connection.status),
            note: `${providerNames.get(String(connection.provider_id)) ?? "Database"} · ${String(connection.host)} / ${String(connection.database_name)}`
          })),
          ...config.providers.map((provider) => ({ id: `model:${provider.id}`, name: provider.name, type: "ai_provider", configured: Boolean(provider.apiKey), status: provider.apiKey ? "connected" : "needs_api_key", model: provider.model }))
        ]
      };
    });

    api.get("/connections/providers", async () => ({
      success: true,
      data: CLOUD_DATABASE_PROVIDERS.map(({ id, name, engine, hint, description }) => ({ id, name, engine, hint, description }))
    }));

    api.get("/connections", async (request) => {
      const principal = requirePrincipal(request);
      const rows = await db`
        SELECT id, provider_id, name, engine, host, database_name, status, last_tested_at, created_at
        FROM cloud_database_connections
        WHERE workspace_id = ${principal.workspaceId}::uuid
        ORDER BY created_at DESC
      `;
      return { success: true, data: rows };
    });

    api.post("/connections", async (request, reply) => {
      const parsed = CloudDatabaseConnectionInput.safeParse(request.body);
      if (!parsed.success) return reply.code(400).send(errorResponse("invalid_database_connection", "Choose a supported provider and enter a connection name and valid connection URI."));
      const principal = requirePrincipal(request);
      if (!config.google.encryptionKey) return reply.code(503).send(errorResponse("credential_vault_unavailable", "The KAAL integration encryption key is not configured. Run the KAAL setup wizard."));
      let probe: { host: string; databaseName: string; engine: "mongodb" | "postgresql" };
      try {
        probe = await probeCloudDatabaseConnection(parsed.data.providerId, parsed.data.connectionString);
      } catch (error) {
        const message = error instanceof Error ? error.message : "Database connection verification failed.";
        return reply.code(400).send(errorResponse("database_connection_failed", message));
      }
      const id = randomUUID();
      const encrypted = encryptSecret(parsed.data.connectionString, config.google.encryptionKey, cloudConnectionAad(principal.workspaceId, id));
      const [saved] = await db`
        INSERT INTO cloud_database_connections (
          id, workspace_id, user_id, provider_id, name, engine, host, database_name, secret_encrypted, status, last_tested_at
        ) VALUES (
          ${id}::uuid, ${principal.workspaceId}::uuid, ${principal.userId}::uuid,
          ${parsed.data.providerId}, ${parsed.data.name}, ${probe.engine}, ${probe.host},
          ${probe.databaseName}, ${encrypted}, 'connected', now()
        )
        RETURNING id, provider_id, name, engine, host, database_name, status, last_tested_at, created_at
      `;
      await db`INSERT INTO audit_events (workspace_id, actor_user_id, action, resource_type, resource_id)
        VALUES (${principal.workspaceId}::uuid, ${principal.userId}::uuid, 'database_connection.created', 'cloud_database_connection', ${id})`;
      return reply.code(201).send({ success: true, data: saved });
    });

    api.post("/connections/:id/test", async (request, reply) => {
      const principal = requirePrincipal(request);
      const parsedId = z.string().uuid().safeParse((request.params as { id: string }).id);
      if (!parsedId.success) return reply.code(400).send(errorResponse("invalid_connection_id", "Connection identifier is invalid."));
      const [connection] = await db`
        SELECT id, provider_id, secret_encrypted
        FROM cloud_database_connections
        WHERE id = ${parsedId.data}::uuid AND workspace_id = ${principal.workspaceId}::uuid
      `;
      if (!connection) return reply.code(404).send(errorResponse("connection_not_found", "Database connection was not found."));
      try {
        if (!config.google.encryptionKey) throw new Error("Integration encryption key is not configured.");
        const row = connection as { id: string; provider_id: string; secret_encrypted: string };
        const providerId = CLOUD_DATABASE_PROVIDERS.find(provider => provider.id === row.provider_id)?.id;
        if (!providerId) throw new Error("Saved database provider is no longer supported.");
        const uri = decryptSecret(row.secret_encrypted, config.google.encryptionKey, cloudConnectionAad(principal.workspaceId, row.id));
        await probeCloudDatabaseConnection(providerId, uri);
        await db`UPDATE cloud_database_connections SET status = 'connected', last_tested_at = now(), last_error_code = NULL, updated_at = now() WHERE id = ${parsedId.data}::uuid`;
        return { success: true, data: { connected: true, status: "connected" } };
      } catch {
        await db`UPDATE cloud_database_connections SET status = 'error', last_tested_at = now(), last_error_code = 'connection_test_failed', updated_at = now() WHERE id = ${parsedId.data}::uuid`;
        return reply.code(502).send(errorResponse("connection_test_failed", "KAAL could not verify this database. Check provider status, credentials, and network access."));
      }
    });

    api.delete("/connections/:id", async (request, reply) => {
      const principal = requirePrincipal(request);
      const parsedId = z.string().uuid().safeParse((request.params as { id: string }).id);
      if (!parsedId.success) return reply.code(400).send(errorResponse("invalid_connection_id", "Connection identifier is invalid."));
      const deleted = await db`DELETE FROM cloud_database_connections WHERE id = ${parsedId.data}::uuid AND workspace_id = ${principal.workspaceId}::uuid RETURNING id`;
      if (!deleted.length) return reply.code(404).send(errorResponse("connection_not_found", "Database connection was not found."));
      await db`INSERT INTO audit_events (workspace_id, actor_user_id, action, resource_type, resource_id)
        VALUES (${principal.workspaceId}::uuid, ${principal.userId}::uuid, 'database_connection.deleted', 'cloud_database_connection', ${parsedId.data})`;
      return { success: true, data: { disconnected: true } };
    });

    api.get("/connections/:id/datasets", async (request, reply) => {
      const principal = requirePrincipal(request);
      const id = z.string().uuid().safeParse((request.params as { id: string }).id);
      if (!id.success) return reply.code(400).send(errorResponse("invalid_connection_id", "Connection identifier is invalid."));
      try {
        const datasets = await listCloudDatabaseDatasets(db, config, principal.workspaceId, principal.userId, id.data);
        if (!datasets) return reply.code(404).send(errorResponse("connection_not_found", "Database connection was not found."));
        return { success: true, data: datasets };
      } catch (error) {
        const message = error instanceof Error ? error.message : "Unable to inspect this database.";
        return reply.code(502).send(errorResponse("database_inspection_failed", message));
      }
    });

    api.post("/connections/:id/datasets/grants", async (request, reply) => {
      const principal = requirePrincipal(request);
      const connectionId = z.string().uuid().safeParse((request.params as { id: string }).id);
      const parsed = z.object({
        datasetType: z.enum(["table", "collection"]),
        schemaName: z.string().max(255).default(""),
        datasetName: z.string().trim().min(1).max(255)
      }).strict().safeParse(request.body);
      if (!connectionId.success) return reply.code(400).send(errorResponse("invalid_connection_id", "Connection identifier is invalid."));
      if (!parsed.success) return reply.code(400).send(errorResponse("invalid_dataset_grant", "Choose a discovered table or collection."));
      const connection = await getOwnedCloudDatabaseConnection(db, config, principal.workspaceId, principal.userId, connectionId.data);
      if (!connection) return reply.code(404).send(errorResponse("connection_not_found", "Database connection was not found."));
      const dataset: DiscoveredDataset = {
        datasetType: parsed.data.datasetType,
        schemaName: parsed.data.schemaName,
        datasetName: parsed.data.datasetName,
        objectType: parsed.data.datasetType
      };
      try {
        const exists = await validateCloudDatabaseDataset(connection, dataset);
        if (!exists) return reply.code(404).send(errorResponse("dataset_not_found", "That table or collection was not found in the connected database."));
        const [grant] = await db`
          INSERT INTO cloud_database_dataset_grants (
            connection_id, workspace_id, user_id, dataset_type, schema_name, dataset_name, access_mode
          ) VALUES (
            ${connection.id}::uuid, ${principal.workspaceId}::uuid, ${principal.userId}::uuid,
            ${dataset.datasetType}, ${dataset.schemaName}, ${dataset.datasetName}, 'read_only'
          )
          ON CONFLICT (connection_id, user_id, dataset_type, schema_name, dataset_name)
          DO UPDATE SET user_id = EXCLUDED.user_id, access_mode = 'read_only'
          RETURNING id, dataset_type, schema_name, dataset_name, access_mode, granted_at
        `;
        await db`INSERT INTO audit_events (workspace_id, actor_user_id, action, resource_type, resource_id)
          VALUES (${principal.workspaceId}::uuid, ${principal.userId}::uuid, 'database_dataset.granted', 'cloud_database_dataset_grant', ${String((grant as { id: string }).id)})`;
        return reply.code(201).send({ success: true, data: grant });
      } catch (error) {
        const message = error instanceof Error ? error.message : "Could not grant database dataset access.";
        return reply.code(502).send(errorResponse("dataset_grant_failed", message));
      }
    });

    api.delete("/connections/:id/datasets/grants/:grantId", async (request, reply) => {
      const principal = requirePrincipal(request);
      const params = request.params as { id: string; grantId: string };
      const connectionId = z.string().uuid().safeParse(params.id);
      const grantId = z.string().uuid().safeParse(params.grantId);
      if (!connectionId.success || !grantId.success) return reply.code(400).send(errorResponse("invalid_dataset_grant", "Dataset grant identifier is invalid."));
      const removed = await db`
        DELETE FROM cloud_database_dataset_grants
        WHERE id = ${grantId.data}::uuid AND connection_id = ${connectionId.data}::uuid
          AND workspace_id = ${principal.workspaceId}::uuid AND user_id = ${principal.userId}::uuid
        RETURNING id
      `;
      if (!removed.length) return reply.code(404).send(errorResponse("dataset_grant_not_found", "Dataset access grant was not found."));
      await db`INSERT INTO audit_events (workspace_id, actor_user_id, action, resource_type, resource_id)
        VALUES (${principal.workspaceId}::uuid, ${principal.userId}::uuid, 'database_dataset.revoked', 'cloud_database_dataset_grant', ${grantId.data})`;
      return { success: true, data: { revoked: true } };
    });

    api.get("/connections/:id/datasets/grants/:grantId/preview", async (request, reply) => {
      const principal = requirePrincipal(request);
      const params = request.params as { id: string; grantId: string };
      const connectionId = z.string().uuid().safeParse(params.id);
      const grantId = z.string().uuid().safeParse(params.grantId);
      const query = z.object({ limit: z.coerce.number().int().min(1).max(50).default(25) }).safeParse(request.query);
      if (!connectionId.success || !grantId.success || !query.success) return reply.code(400).send(errorResponse("invalid_dataset_preview", "Dataset preview request is invalid."));
      const [owned] = await db`SELECT id FROM cloud_database_connections WHERE id = ${connectionId.data}::uuid AND workspace_id = ${principal.workspaceId}::uuid AND user_id = ${principal.userId}::uuid`;
      if (!owned) return reply.code(404).send(errorResponse("connection_not_found", "Database connection was not found."));
      try {
        const [grant] = await db`SELECT id FROM cloud_database_dataset_grants WHERE id = ${grantId.data}::uuid AND connection_id = ${connectionId.data}::uuid AND workspace_id = ${principal.workspaceId}::uuid AND user_id = ${principal.userId}::uuid`;
        if (!grant) return reply.code(403).send(errorResponse("dataset_access_not_granted", "Grant read-only access to this dataset before previewing it."));
        const preview = await previewGrantedCloudDatabaseDataset(db, config, principal.workspaceId, principal.userId, grantId.data, query.data.limit);
        return { success: true, data: preview };
      } catch (error) {
        const message = error instanceof Error ? error.message : "Dataset preview failed.";
        return reply.code(502).send(errorResponse("dataset_preview_failed", message));
      }
    });

    api.get("/database/access", async (request) => {
      const principal = requirePrincipal(request);
      const rows = await listAccessibleCloudDatabaseDatasets(db, principal.workspaceId, principal.userId, 100);
      return { success: true, data: rows };
    });

    api.get("/database/access/:grantId/preview", async (request, reply) => {
      const principal = requirePrincipal(request);
      const grantId = z.string().uuid().safeParse((request.params as { grantId: string }).grantId);
      const query = z.object({ limit: z.coerce.number().int().min(1).max(50).default(20) }).safeParse(request.query);
      if (!grantId.success || !query.success) return reply.code(400).send(errorResponse("invalid_dataset_preview", "Dataset preview request is invalid."));
      try {
        const preview = await previewGrantedCloudDatabaseDataset(db, config, principal.workspaceId, principal.userId, grantId.data, query.data.limit);
        return { success: true, data: preview };
      } catch (error) {
        const message = error instanceof Error ? error.message : "Dataset preview failed.";
        return reply.code(403).send(errorResponse("dataset_preview_unavailable", message));
      }
    });

    api.get("/google/drive/files", async (request, reply) => {
      const principal = requirePrincipal(request);
      const parsed = z.object({
        q: z.string().trim().max(200).optional(),
        pageSize: z.coerce.number().int().min(1).max(50).default(20)
      }).safeParse(request.query);
      if (!parsed.success) return reply.code(400).send(errorResponse("invalid_drive_search", "Drive search query or page size is invalid."));
      try {
        const data = await searchGoogleDriveFiles(db, config, principal.workspaceId, principal.userId, parsed.data.q ?? "", parsed.data.pageSize);
        return { success: true, data };
      } catch (error) {
        const message = error instanceof Error ? error.message : "Google Drive search failed.";
        return reply.code(403).send(errorResponse("drive_unavailable", message));
      }
    });

    api.get("/google/status", async (request) => {
      const principal = requirePrincipal(request);
      return { success: true, data: await getGoogleConnectionStatus(db, config, principal.workspaceId, principal.userId) };
    });

    api.post("/google/connect", async (request, reply) => {
      const principal = requirePrincipal(request);
      try {
        const authorizationUrl = await createGoogleAuthorizationUrl(db, config, principal);
        return { success: true, data: { authorizationUrl } };
      } catch {
        return reply.code(503).send(errorResponse("google_oauth_not_configured", "Google OAuth is not configured on the KAAL server. Check the Google client credentials and encryption key."));
      }
    });

    api.delete("/google/connection", async (request) => {
      const principal = requirePrincipal(request);
      const disconnected = await disconnectGoogle(db, config, principal.workspaceId, principal.userId);
      return { success: true, data: { disconnected } };
    });

    api.post("/integrations/whatsapp/contacts", async (request, reply) => {
      const parsed = WhatsAppContactInput.safeParse(request.body);
      if (!parsed.success) return reply.code(400).send(errorResponse("invalid_whatsapp_contact", "Use a WhatsApp ID with 8–15 digits."));
      const principal = requirePrincipal(request);
      const waId = parsed.data.waId.replace(/^\+/, "");
      const [contact] = await db`
        INSERT INTO whatsapp_contacts (workspace_id, user_id, wa_id, label)
        VALUES (${principal.workspaceId}::uuid, ${principal.userId}::uuid, ${waId}, ${parsed.data.label ?? null})
        ON CONFLICT (workspace_id, wa_id) DO UPDATE SET user_id = EXCLUDED.user_id, label = EXCLUDED.label, enabled = true
        RETURNING id, wa_id, label, enabled, created_at
      `;
      return reply.code(201).send({ success: true, data: contact });
    });

    api.get("/integrations/whatsapp/contacts", async (request) => {
      const principal = requirePrincipal(request);
      const contacts = await db`SELECT id, wa_id, label, enabled, created_at FROM whatsapp_contacts WHERE workspace_id = ${principal.workspaceId}::uuid ORDER BY created_at DESC`;
      return { success: true, data: contacts };
    });

    api.delete("/integrations/whatsapp/contacts/:id", async (request, reply) => {
      const principal = requirePrincipal(request);
      const id = (request.params as { id: string }).id;
      const deleted = await db`UPDATE whatsapp_contacts SET enabled = false WHERE id = ${id}::uuid AND workspace_id = ${principal.workspaceId}::uuid RETURNING id`;
      if (!deleted.length) return reply.code(404).send(errorResponse("contact_not_found", "WhatsApp contact not found."));
      return { success: true, data: { disconnected: true } };
    });

    api.get("/devices", async (request) => {
      const principal = requirePrincipal(request);
      const rows = await db`SELECT id, name, platform, granted_capabilities, CASE WHEN status <> 'revoked' AND last_seen_at < now() - interval '5 minutes' THEN 'offline' ELSE status END AS status, last_seen_at, created_at FROM devices WHERE workspace_id = ${principal.workspaceId}::uuid ORDER BY created_at DESC`;
      return { success: true, data: rows };
    });

    api.post("/devices/pairing", async (request, reply) => {
      const parsed = PairingCreateInput.safeParse(request.body ?? {});
      if (!parsed.success) return reply.code(400).send(errorResponse("invalid_pairing_request", "Pairing capability list is invalid."));
      const principal = requirePrincipal(request);
      const code = randomToken(9).replace(/[-_]/g, "X").slice(0, 12).toUpperCase();
      const capabilities = [...new Set(parsed.data.capabilities.filter((capability) => allowedDeviceCapabilities.has(capability)))];
      await db`INSERT INTO device_pairing_codes (workspace_id, code_hash, granted_capabilities, expires_at) VALUES (${principal.workspaceId}::uuid, ${sha256(code)}, ${capabilities}, now() + interval '5 minutes')`;
      return reply.code(201).send({ success: true, data: { code, expiresInSeconds: 300, grantedCapabilities: capabilities, note: "This one-time code expires in five minutes. Share it only with your own paired KAAL companion." } });
    });

    api.delete("/devices/:id", async (request, reply) => {
      const principal = requirePrincipal(request);
      const id = (request.params as { id: string }).id;
      const rows = await db`UPDATE devices SET status = 'revoked', revoked_at = now() WHERE id = ${id}::uuid AND workspace_id = ${principal.workspaceId}::uuid RETURNING id`;
      if (!rows.length) return reply.code(404).send(errorResponse("device_not_found", "Device not found."));
      return { success: true, data: { revoked: true } };
    });
  }, { prefix: "/api/v1" });

  app.setErrorHandler((error, request, reply) => {
    request.log.error({ err: error }, "Unhandled request error");
    const status = error instanceof Error && "statusCode" in error && typeof error.statusCode === "number" && error.statusCode >= 400 && error.statusCode <= 599 ? error.statusCode : 500;
    return reply.code(status).send(errorResponse(status >= 500 ? "internal_error" : "bad_request", status >= 500 ? "An unexpected KAAL API error occurred." : (error instanceof Error ? error.message : "Invalid request.")));
  });

  return app;
}
