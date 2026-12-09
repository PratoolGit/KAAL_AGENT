import { createHmac } from "node:crypto";
import { constantTimeEqual } from "../security.js";

export function verifyMetaSignature(rawBody: Buffer, signatureHeader: string | undefined, appSecret: string): boolean {
  if (!signatureHeader?.startsWith("sha256=") || !appSecret) return false;
  const supplied = signatureHeader.slice("sha256=".length).toLowerCase();
  const expected = createHmac("sha256", appSecret).update(rawBody).digest("hex");
  return /^[a-f0-9]{64}$/.test(supplied) && constantTimeEqual(supplied, expected);
}

export interface InboundWhatsAppText {
  id: string;
  from: string;
  text: string;
}

export function extractInboundTextEvents(payload: unknown): InboundWhatsAppText[] {
  if (!payload || typeof payload !== "object") return [];
  const entries = (payload as { entry?: unknown[] }).entry;
  if (!Array.isArray(entries)) return [];
  const result: InboundWhatsAppText[] = [];
  for (const entry of entries) {
    if (!entry || typeof entry !== "object") continue;
    const changes = (entry as { changes?: unknown[] }).changes;
    if (!Array.isArray(changes)) continue;
    for (const change of changes) {
      if (!change || typeof change !== "object") continue;
      const value = (change as { value?: { messages?: unknown[] } }).value;
      if (!Array.isArray(value?.messages)) continue;
      for (const message of value.messages) {
        if (!message || typeof message !== "object") continue;
        const item = message as { id?: unknown; from?: unknown; type?: unknown; text?: { body?: unknown } };
        if (item.type !== "text" || typeof item.id !== "string" || typeof item.from !== "string" || typeof item.text?.body !== "string") continue;
        const text = item.text.body.trim();
        if (text) result.push({ id: item.id, from: item.from, text: text.slice(0, 12000) });
      }
    }
  }
  return result;
}
