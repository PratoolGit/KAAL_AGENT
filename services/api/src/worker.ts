import "dotenv/config";
import { loadConfig } from "./config.js";
import { createDatabase, ensureBootstrapWorkspace } from "./db.js";
import type { Database } from "./db.js";
import { completeChat } from "./ai/router.js";
import { buildChatSystemPrompt } from "./agent/prompts.js";
import { searchMemories } from "./memory/service.js";
import { randomToken } from "./security.js";
import { expirePendingApprovals, recoverInterruptedSteps, runNextTaskStep } from "./execution/engine.js";

const config = loadConfig();
const db = createDatabase(config);
const workerId = `kaal-worker-${process.pid}-${randomToken(6)}`;

async function claimInboxItem(database: Database) {
  return database.begin(async (tx) => {
    const [item] = await tx`
      SELECT * FROM whatsapp_inbox WHERE status = 'queued'
      ORDER BY received_at ASC LIMIT 1 FOR UPDATE SKIP LOCKED
    `;
    if (!item) return null;
    const [claimed] = await tx`
      UPDATE whatsapp_inbox SET status = 'processing', attempts = attempts + 1, processing_started_at = now()
      WHERE id = ${(item as { id: string }).id}::uuid RETURNING *
    `;
    return claimed ?? null;
  });
}

async function sendWhatsAppText(to: string, text: string): Promise<void> {
  if (!config.whatsapp.accessToken || !config.whatsapp.phoneNumberId) throw new Error("WhatsApp Business credentials are not configured.");
  const endpoint = `https://graph.facebook.com/${config.whatsapp.graphVersion}/${config.whatsapp.phoneNumberId}/messages`;
  const response = await fetch(endpoint, {
    method: "POST",
    headers: { authorization: `Bearer ${config.whatsapp.accessToken}`, "content-type": "application/json" },
    body: JSON.stringify({ messaging_product: "whatsapp", recipient_type: "individual", to, type: "text", text: { preview_url: false, body: text.slice(0, 4000) } }),
    signal: AbortSignal.timeout(20000)
  });
  if (!response.ok) throw new Error(`Meta Graph API returned HTTP ${response.status}.`);
}

async function processInboxItem(item: Record<string, unknown>): Promise<void> {
  const id = String(item.id);
  const waId = String(item.wa_id);
  try {
    const [contact] = await db`
      SELECT workspace_id, user_id FROM whatsapp_contacts WHERE workspace_id = ${config.workspaceId}::uuid AND wa_id = ${waId} AND enabled = true LIMIT 1
    `;
    if (!contact) {
      await db`UPDATE whatsapp_inbox SET status = 'ignored', last_error = 'Sender is not registered in this KAAL workspace.', processed_at = now() WHERE id = ${id}::uuid`;
      return;
    }
    const workspaceId = String((contact as { workspace_id: string }).workspace_id);
    const userId = String((contact as { user_id: string }).user_id);
    const [conversation] = await db`
      INSERT INTO conversations (workspace_id, user_id, title, source, external_thread_id)
      VALUES (${workspaceId}::uuid, ${userId}::uuid, 'WhatsApp conversation', 'whatsapp', ${waId})
      ON CONFLICT (workspace_id, source, external_thread_id) WHERE external_thread_id IS NOT NULL
      DO UPDATE SET updated_at = now() RETURNING id
    `;
    const conversationId = String((conversation as { id: string }).id);
    await db`UPDATE whatsapp_inbox SET workspace_id = ${workspaceId}::uuid WHERE id = ${id}::uuid`;
    await db`INSERT INTO messages (conversation_id, role, content, metadata) VALUES (${conversationId}::uuid, 'user', ${String(item.message_text)}, ${db.json({ source: "whatsapp_business", providerMessageId: String(item.provider_message_id) })})`;
    const [history, memories] = await Promise.all([
      db`SELECT role, content FROM messages WHERE conversation_id = ${conversationId}::uuid ORDER BY created_at DESC LIMIT 16`,
      searchMemories(db, workspaceId, String(item.message_text), 6)
    ]);
    const response = await completeChat(config.providers, [
      { role: "system", content: buildChatSystemPrompt(memories) },
      ...history.reverse().map((row) => ({ role: (row as { role: "user" | "assistant" }).role, content: String((row as { content: string }).content) }))
    ], { timeoutMs: config.modelTimeoutMs, maxTokens: config.maxModelTokens });
    await db`INSERT INTO messages (conversation_id, role, content, metadata) VALUES (${conversationId}::uuid, 'assistant', ${response.content}, ${db.json({ providerId: response.providerId, model: response.model, source: "whatsapp_business" })})`;
    await sendWhatsAppText(waId, response.content);
    await db`INSERT INTO provider_usage (workspace_id, conversation_id, provider_id, model, input_tokens, output_tokens, latency_ms, fallback_used)
      VALUES (${workspaceId}::uuid, ${conversationId}::uuid, ${response.providerId}, ${response.model}, ${response.inputTokens ?? null}, ${response.outputTokens ?? null}, ${response.latencyMs}, ${response.fallbackUsed})`;
    await db`UPDATE whatsapp_inbox SET status = 'sent', last_error = NULL, processed_at = now() WHERE id = ${id}::uuid`;
  } catch (error) {
    const reason = error instanceof Error ? error.message.slice(0, 500) : "Unknown WhatsApp worker error";
    // Do not automatically retry an outbound send after an ambiguous timeout: Meta may
    // already have accepted it, and a blind retry could deliver a duplicate message.
    await db`UPDATE whatsapp_inbox SET status = 'failed', last_error = ${reason}, processed_at = now() WHERE id = ${id}::uuid`;
    console.error(`[KAAL WhatsApp worker] ${reason}`);
  }
}

let stopped = false;
process.once("SIGINT", () => { stopped = true; });
process.once("SIGTERM", () => { stopped = true; });

try {
  await ensureBootstrapWorkspace(db, config);
  const recovered = await recoverInterruptedSteps(db);
  if (recovered.requeued || recovered.failed) console.warn(`Recovered task steps: ${recovered.requeued} requeued, ${recovered.failed} marked failed for manual review.`);
  const interrupted = await db`
    UPDATE whatsapp_inbox
    SET status = 'failed',
        last_error = 'Worker was interrupted during processing; outbound delivery may be unknown. Review manually before retrying.',
        processed_at = now()
    WHERE status = 'processing'
      AND processing_started_at < now() - interval '3 minutes'
    RETURNING id
  `;
  if (interrupted.length) console.warn(`Marked ${interrupted.length} interrupted WhatsApp item(s) for manual review; no automatic resend was attempted.`);
  console.info(`KAAL worker ${workerId} started; task execution and WhatsApp inbox processing are active.`);
  while (!stopped) {
    await expirePendingApprovals(db);
    const didTaskWork = await runNextTaskStep(db, workerId, config);
    const item = await claimInboxItem(db);
    if (item) await processInboxItem(item as Record<string, unknown>);
    else if (!didTaskWork) await new Promise((resolve) => setTimeout(resolve, 1200));
  }
} finally {
  await db.end({ timeout: 5 });
}
