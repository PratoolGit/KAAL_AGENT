import { describe, expect, it } from "vitest";
import { getTool, listToolDescriptions, listTools } from "./registry.js";

describe("KAAL built-in tool registry", () => {
  it("exposes only the registered built-in capabilities", () => {
    expect(listTools().map(tool => tool.id).sort()).toEqual(["memory.save", "memory.search", "task.list"]);
  });
  it("requires exact approval for persistent memory writes", () => {
    const tool = getTool("memory.save");
    expect(tool?.requiresApproval).toBe(true);
    expect(tool?.idempotent).toBe(false);
  });
  it("documents the structured input contract for planning", () => {
    const descriptions = listToolDescriptions();
    expect(descriptions.find(tool => tool.id === "memory.search")?.inputSchema).toBeTruthy();
    expect(() => getTool("memory.search")?.inputSchema.parse({ query: "preferences" })).not.toThrow();
    expect(() => getTool("memory.search")?.inputSchema.parse({ query: "" })).toThrow();
  });
});
