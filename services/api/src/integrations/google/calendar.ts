import type { Database } from "../../db.js";
import type { AppConfig } from "../../config.js";
import { googleApiRequest } from "./service.js";

interface CalendarEventList {
  items?: Array<{
    id: string; summary?: string; description?: string; status?: string;
    htmlLink?: string; start?: { dateTime?: string; date?: string }; end?: { dateTime?: string; date?: string };
  }>;
}

export async function listCalendarEvents(db: Database, config: AppConfig, workspaceId: string, userId: string, input: { timeMin?: string; timeMax?: string; maxResults: number }) {
  const now = Date.now();
  const timeMin = input.timeMin ?? new Date(now).toISOString();
  const timeMax = input.timeMax ?? new Date(now + 30 * 24 * 60 * 60 * 1000).toISOString();
  if (new Date(timeMin).getTime() >= new Date(timeMax).getTime()) throw new Error("Calendar range end must be after its start.");
  const url = new URL("https://www.googleapis.com/calendar/v3/calendars/primary/events");
  url.searchParams.set("timeMin", timeMin);
  url.searchParams.set("timeMax", timeMax);
  url.searchParams.set("maxResults", String(Math.min(50, Math.max(1, input.maxResults))));
  url.searchParams.set("singleEvents", "true");
  url.searchParams.set("orderBy", "startTime");
  const result = await googleApiRequest<CalendarEventList>(db, config, workspaceId, userId, url.toString());
  return {
    count: result.items?.length ?? 0,
    events: (result.items ?? []).map(event => ({
      id: event.id, summary: event.summary ?? "(no title)", description: event.description ?? "",
      status: event.status ?? "confirmed", htmlLink: event.htmlLink ?? null,
      start: event.start?.dateTime ?? event.start?.date ?? null,
      end: event.end?.dateTime ?? event.end?.date ?? null
    }))
  };
}

export async function createCalendarEvent(db: Database, config: AppConfig, workspaceId: string, userId: string, input: { summary: string; description?: string; startDateTime: string; endDateTime: string }) {
  if (new Date(input.startDateTime).getTime() >= new Date(input.endDateTime).getTime()) {
    throw new Error("Calendar event end must be after its start.");
  }
  const event = {
    summary: input.summary,
    ...(input.description ? { description: input.description } : {}),
    start: { dateTime: input.startDateTime },
    end: { dateTime: input.endDateTime }
  };
  const result = await googleApiRequest<{ id: string; htmlLink?: string; status?: string }>(
    db, config, workspaceId, userId,
    "https://www.googleapis.com/calendar/v3/calendars/primary/events",
    { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(event) }
  );
  return { eventId: result.id, htmlLink: result.htmlLink ?? null, status: result.status ?? "confirmed", created: true, summary: input.summary };
}
