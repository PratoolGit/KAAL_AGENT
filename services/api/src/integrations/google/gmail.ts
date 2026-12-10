import type { Database } from "../../db.js";
import type { AppConfig } from "../../config.js";
import { googleApiRequest } from "./service.js";

interface GmailMessageList { messages?: Array<{ id: string; threadId: string }>; resultSizeEstimate?: number }
interface GmailMessage {
  id: string; threadId: string; snippet?: string;
  payload?: { headers?: Array<{ name: string; value: string }> };
}
interface GmailDraft { id: string; message?: { id?: string; threadId?: string } }

function header(message: GmailMessage, name: string): string | undefined {
  return message.payload?.headers?.find(item => item.name.toLowerCase() === name.toLowerCase())?.value;
}
function encodeRawEmail(input: { to: string; subject: string; body: string }): string {
  if (/[\r\n]/.test(input.to) || /[\r\n]/.test(input.subject)) throw new Error("Email address and subject cannot contain line breaks.");
  const body = input.body.replace(/\r?\n/g, "\r\n");
  const raw = [
    `To: ${input.to}`,
    `Subject: ${input.subject.replace(/[\r\n]/g, " ")}`,
    "MIME-Version: 1.0",
    "Content-Type: text/plain; charset=UTF-8",
    "Content-Transfer-Encoding: 8bit",
    "",
    body
  ].join("\r\n");
  return Buffer.from(raw, "utf8").toString("base64").replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
}

export async function searchGmail(db: Database, config: AppConfig, workspaceId: string, userId: string, query: string, maxResults: number) {
  const url = new URL("https://gmail.googleapis.com/gmail/v1/users/me/messages");
  url.searchParams.set("q", query);
  url.searchParams.set("maxResults", String(Math.min(10, Math.max(1, maxResults))));
  const list = await googleApiRequest<GmailMessageList>(db, config, workspaceId, userId, url.toString());
  const messages = await Promise.all((list.messages ?? []).map(async item => {
    const detailUrl = new URL(`https://gmail.googleapis.com/gmail/v1/users/me/messages/${encodeURIComponent(item.id)}`);
    detailUrl.searchParams.set("format", "metadata");
    for (const name of ["Subject", "From", "To", "Date"]) detailUrl.searchParams.append("metadataHeaders", name);
    const detail = await googleApiRequest<GmailMessage>(db, config, workspaceId, userId, detailUrl.toString());
    return {
      id: detail.id, threadId: detail.threadId, snippet: detail.snippet ?? "",
      subject: header(detail, "Subject") ?? "(no subject)",
      from: header(detail, "From") ?? "", to: header(detail, "To") ?? "",
      date: header(detail, "Date") ?? ""
    };
  }));
  return { estimatedTotal: list.resultSizeEstimate ?? messages.length, count: messages.length, messages };
}

export async function createGmailDraft(db: Database, config: AppConfig, workspaceId: string, userId: string, input: { to: string; subject: string; body: string }) {
  const data = await googleApiRequest<GmailDraft>(
    db, config, workspaceId, userId,
    "https://gmail.googleapis.com/gmail/v1/users/me/drafts",
    { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ message: { raw: encodeRawEmail(input) } }) }
  );
  return { draftId: data.id, messageId: data.message?.id ?? null, created: true, recipient: input.to, subject: input.subject };
}

export async function sendGmailMessage(db: Database, config: AppConfig, workspaceId: string, userId: string, input: { to: string; subject: string; body: string }) {
  const data = await googleApiRequest<{ id: string; threadId: string }>(
    db, config, workspaceId, userId,
    "https://gmail.googleapis.com/gmail/v1/users/me/messages/send",
    { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ raw: encodeRawEmail(input) }) }
  );
  return { messageId: data.id, threadId: data.threadId, sent: true, recipient: input.to, subject: input.subject };
}
