import { describe, expect, it } from "vitest";
import { getTool, listToolDescriptions, listTools } from "./registry.js";

describe("KAAL built-in and Google tool registry", () => {
  it("registers read-only and side-effecting tools separately", () => {
    expect(listTools().map(tool => tool.id).sort()).toEqual([
      "calendar.create_event", "calendar.list_events", "database.list_accessible", "database.preview_dataset", "drive.search_files", "gmail.create_draft",
      "gmail.search", "gmail.send", "memory.save", "memory.search", "task.list"
    ]);
  });
  it("requires approval for drafts, email sending and calendar writes", () => {
    for (const id of ["memory.save", "gmail.create_draft", "gmail.send", "calendar.create_event"]) {
      expect(getTool(id)?.requiresApproval).toBe(true);
      expect(getTool(id)?.idempotent).toBe(false);
    }
    expect(getTool("gmail.search")?.requiresApproval).toBe(false);
    expect(getTool("calendar.list_events")?.requiresApproval).toBe(false);
    expect(getTool("drive.search_files")?.requiresApproval).toBe(false);
    expect(getTool("drive.search_files")?.idempotent).toBe(true);
    expect(getTool("database.preview_dataset")?.requiresApproval).toBe(false);
    expect(getTool("database.preview_dataset")?.idempotent).toBe(true);
  });
  it("validates exact structured connector inputs and rejects extra properties", () => {
    expect(() => getTool("gmail.search")?.inputSchema.parse({ query: "from:person@example.com" })).not.toThrow();
    expect(() => getTool("gmail.search")?.inputSchema.parse({ query: "in:anywhere", recipient: "someone" })).toThrow();
    expect(() => getTool("gmail.send")?.inputSchema.parse({ to: "bad", subject: "hello", body: "text" })).toThrow();
    expect(() => getTool("calendar.create_event")?.inputSchema.parse({
      summary: "Review", startDateTime: "not-a-date", endDateTime: "2026-12-10T11:00:00Z"
    })).toThrow();
  });
  it("documents input schemas for model planning", () => {
    const descriptions = listToolDescriptions();
    expect(descriptions.find(tool => tool.id === "gmail.search")?.inputSchema).toBeTruthy();
    expect(descriptions.find(tool => tool.id === "calendar.create_event")?.inputSchema).toBeTruthy();
    expect(descriptions.find(tool => tool.id === "drive.search_files")?.inputSchema).toBeTruthy();
    expect(descriptions.find(tool => tool.id === "database.preview_dataset")?.inputSchema).toBeTruthy();
    expect(() => getTool("database.preview_dataset")?.inputSchema.parse({ grantId: "not-a-uuid" })).toThrow();
  });
});
