import { z } from "zod";
import type { Database } from "../db.js";
import { createMemory, searchMemories } from "../memory/service.js";

export interface ToolContext {
  db: Database;
  workspaceId: string;
  userId: string;
}
export interface KaalTool {
  id: string;
  description: string;
  capability: string;
  risk: "low" | "medium" | "high";
  environment: "cloud";
  requiresApproval: boolean;
  idempotent: boolean;
  inputSchema: z.ZodType;
  execute(context: ToolContext, input: Record<string, unknown>): Promise<unknown>;
}

const tools: KaalTool[] = [
  {
    id: "memory.search",
    description: "Search the user's own long-term KAAL memories. Use this to retrieve saved preferences, facts, and project context.",
    capability: "memory.search", risk: "low", environment: "cloud", requiresApproval: false, idempotent: true,
    inputSchema: z.object({ query: z.string().min(1).max(500) }),
    execute: async (context, input) => {
      const rows = await searchMemories(context.db, context.workspaceId, String(input.query), 8);
      return { count: rows.length, memories: rows.map(row => ({ id: row.id, category: row.category, content: row.content, importance: row.importance })) };
    }
  },
  {
    id: "memory.save",
    description: "Save a user-approved fact or preference into long-term KAAL memory. This writes persistent user data and always requires owner approval.",
    capability: "memory.create", risk: "medium", environment: "cloud", requiresApproval: true, idempotent: false,
    inputSchema: z.object({
      category: z.enum(["profile", "conversational", "project", "task", "knowledge", "routine"]),
      content: z.string().trim().min(1).max(4000),
      importance: z.number().int().min(1).max(5).default(3)
    }),
    execute: async (context, input) => {
      const memory = await createMemory(context.db, {
        workspaceId: context.workspaceId, userId: context.userId,
        category: input.category as "profile" | "conversational" | "project" | "task" | "knowledge" | "routine",
        content: String(input.content), importance: Number(input.importance), source: "agent-approved"
      });
      return { id: memory.id, category: memory.category, content: memory.content, saved: true };
    }
  },
  {
    id: "task.list",
    description: "List the user's recent KAAL tasks and their current statuses.",
    capability: "task.read", risk: "low", environment: "cloud", requiresApproval: false, idempotent: true,
    inputSchema: z.object({ limit: z.number().int().min(1).max(20).default(10) }),
    execute: async (context, input) => {
      const rows = await context.db`SELECT id, objective, status, created_at FROM tasks WHERE workspace_id = ${context.workspaceId}::uuid ORDER BY created_at DESC LIMIT ${Number(input.limit)}`;
      return { count: rows.length, tasks: rows };
    }
  }
];

export function getTool(id: string): KaalTool | undefined {
  return tools.find(tool => tool.id === id);
}
export function listToolDescriptions() {
  return tools.map(tool => ({
    id: tool.id, description: tool.description, capability: tool.capability,
    risk: tool.risk, environment: tool.environment, requiresApproval: tool.requiresApproval,
    inputSchema: z.toJSONSchema(tool.inputSchema)
  }));
}
export function listTools() {
  return tools.map(({ id, description, capability, risk, environment, requiresApproval, idempotent }) =>
    ({ id, description, capability, risk, environment, requiresApproval, idempotent }));
}
