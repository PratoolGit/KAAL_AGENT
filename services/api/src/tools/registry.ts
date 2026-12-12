import { z } from "zod";
import type { AppConfig } from "../config.js";
import type { Database } from "../db.js";
import { createMemory, searchMemories } from "../memory/service.js";
import { createGmailDraft, searchGmail, sendGmailMessage } from "../integrations/google/gmail.js";
import { createCalendarEvent, listCalendarEvents } from "../integrations/google/calendar.js";
import { searchGoogleDriveFiles } from "../integrations/google/drive.js";
import { listAccessibleCloudDatabaseDatasets, previewGrantedCloudDatabaseDataset } from "../integrations/cloud-database-access.js";

export interface ToolContext {
  db: Database;
  config: AppConfig;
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

const emailFields = {
  to: z.string().email().max(254),
  subject: z.string().trim().min(1).max(250),
  body: z.string().min(1).max(20000)
};

const tools: KaalTool[] = [
  {
    id: "memory.search",
    description: "Search the user's own long-term KAAL memories. Use this to retrieve saved preferences, facts, and project context.",
    capability: "memory.search", risk: "low", environment: "cloud", requiresApproval: false, idempotent: true,
    inputSchema: z.object({ query: z.string().trim().min(1).max(500) }).strict(),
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
    }).strict(),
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
    inputSchema: z.object({ limit: z.number().int().min(1).max(20).default(10) }).strict(),
    execute: async (context, input) => {
      const rows = await context.db`SELECT id, objective, status, created_at FROM tasks WHERE workspace_id = ${context.workspaceId}::uuid ORDER BY created_at DESC LIMIT ${Number(input.limit)}`;
      return { count: rows.length, tasks: rows };
    }
  },
  {
    id: "gmail.search",
    description: "Search the connected Gmail mailbox and return matching message headers and snippets. Does not modify mail.",
    capability: "gmail.read", risk: "low", environment: "cloud", requiresApproval: false, idempotent: true,
    inputSchema: z.object({ query: z.string().trim().min(1).max(500), maxResults: z.number().int().min(1).max(10).default(5) }).strict(),
    execute: async (context, input) => searchGmail(context.db, context.config, context.workspaceId, context.userId, String(input.query), Number(input.maxResults))
  },
  {
    id: "gmail.create_draft",
    description: "Create a draft in the connected Gmail account. Always requires owner approval before writing a draft.",
    capability: "gmail.draft", risk: "medium", environment: "cloud", requiresApproval: true, idempotent: false,
    inputSchema: z.object(emailFields).strict(),
    execute: async (context, input) => createGmailDraft(context.db, context.config, context.workspaceId, context.userId, {
      to: String(input.to), subject: String(input.subject), body: String(input.body)
    })
  },
  {
    id: "gmail.send",
    description: "Send an email from the connected Gmail account. High-impact external communication; always requires exact owner approval.",
    capability: "gmail.send", risk: "high", environment: "cloud", requiresApproval: true, idempotent: false,
    inputSchema: z.object(emailFields).strict(),
    execute: async (context, input) => sendGmailMessage(context.db, context.config, context.workspaceId, context.userId, {
      to: String(input.to), subject: String(input.subject), body: String(input.body)
    })
  },
  {
    id: "calendar.list_events",
    description: "List events from the connected user's primary Google Calendar within an ISO-8601 time range. Read-only.",
    capability: "calendar.read", risk: "low", environment: "cloud", requiresApproval: false, idempotent: true,
    inputSchema: z.object({
      timeMin: z.string().datetime({ offset: true }).optional(),
      timeMax: z.string().datetime({ offset: true }).optional(),
      maxResults: z.number().int().min(1).max(50).default(15)
    }).strict(),
    execute: async (context, input) => listCalendarEvents(context.db, context.config, context.workspaceId, context.userId, {
      ...(typeof input.timeMin === "string" ? { timeMin: input.timeMin } : {}),
      ...(typeof input.timeMax === "string" ? { timeMax: input.timeMax } : {}),
      maxResults: Number(input.maxResults)
    })
  },
  {
    id: "database.list_accessible",
    description: "List only the database tables and MongoDB collections that the owner has explicitly granted to KAAL for read-only use.",
    capability: "database.read", risk: "low", environment: "cloud", requiresApproval: false, idempotent: true,
    inputSchema: z.object({ limit: z.number().int().min(1).max(100).default(50) }).strict(),
    execute: async (context, input) => {
      const datasets = await listAccessibleCloudDatabaseDatasets(context.db, context.workspaceId, context.userId, Number(input.limit));
      return { count: datasets.length, datasets };
    }
  },
  {
    id: "database.preview_dataset",
    description: "Preview a bounded number of records from one owner-granted database dataset. Only saved read-only table or collection grants can be used. Never accepts a SQL statement or arbitrary MongoDB filter.",
    capability: "database.read", risk: "low", environment: "cloud", requiresApproval: false, idempotent: true,
    inputSchema: z.object({ grantId: z.string().uuid(), maxRows: z.number().int().min(1).max(50).default(20) }).strict(),
    execute: async (context, input) => previewGrantedCloudDatabaseDataset(
      context.db, context.config, context.workspaceId, context.userId, String(input.grantId), Number(input.maxRows)
    )
  },
  {
    id: "drive.search_files",
    description: "Search filenames and full-text metadata for files available to KAAL in the connected Google Drive. Returns file metadata and links only; does not download file contents.",
    capability: "drive.read", risk: "low", environment: "cloud", requiresApproval: false, idempotent: true,
    inputSchema: z.object({ query: z.string().trim().max(200).default(""), maxResults: z.number().int().min(1).max(50).default(10) }).strict(),
    execute: async (context, input) => searchGoogleDriveFiles(context.db, context.config, context.workspaceId, context.userId, String(input.query), Number(input.maxResults))
  },
  {
    id: "calendar.create_event",
    description: "Create a timed event on the connected user's primary Google Calendar. Always requires owner approval; do not add guests or send invitations.",
    capability: "calendar.events.create", risk: "medium", environment: "cloud", requiresApproval: true, idempotent: false,
    inputSchema: z.object({
      summary: z.string().trim().min(1).max(250),
      description: z.string().max(4000).optional(),
      startDateTime: z.string().datetime({ offset: true }),
      endDateTime: z.string().datetime({ offset: true })
    }).strict(),
    execute: async (context, input) => createCalendarEvent(context.db, context.config, context.workspaceId, context.userId, {
      summary: String(input.summary),
      ...(typeof input.description === "string" ? { description: input.description } : {}),
      startDateTime: String(input.startDateTime), endDateTime: String(input.endDateTime)
    })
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
