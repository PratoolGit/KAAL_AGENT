import type { Database } from "../db.js";
import type { MemoryCategory } from "@kaal/contracts";

export interface MemoryRecord {
  id: string;
  category: MemoryCategory;
  content: string;
  source: string;
  importance: number;
  createdAt: string;
  updatedAt: string;
  expiresAt: string | null;
}

function mapMemory(row: Record<string, unknown>): MemoryRecord {
  return {
    id: String(row.id),
    category: row.category as MemoryCategory,
    content: String(row.content),
    source: String(row.source),
    importance: Number(row.importance),
    createdAt: new Date(String(row.created_at)).toISOString(),
    updatedAt: new Date(String(row.updated_at)).toISOString(),
    expiresAt: row.expires_at ? new Date(String(row.expires_at)).toISOString() : null
  };
}

export async function createMemory(db: Database, input: {
  workspaceId: string; userId: string; category: MemoryCategory; content: string;
  source?: string; importance?: number; expiresAt?: string | null;
}): Promise<MemoryRecord> {
  const [row] = await db`
    INSERT INTO memories (workspace_id, user_id, category, content, source, importance, expires_at)
    VALUES (${input.workspaceId}::uuid, ${input.userId}::uuid, ${input.category}, ${input.content}, ${input.source ?? "user"}, ${input.importance ?? 3}, ${input.expiresAt ?? null})
    RETURNING *
  `;
  return mapMemory(row as Record<string, unknown>);
}

export async function searchMemories(db: Database, workspaceId: string, query: string, limit = 6): Promise<MemoryRecord[]> {
  const cleaned = query.trim();
  if (!cleaned) return [];
  const rows = await db`
    SELECT *,
      CASE WHEN search_vector @@ websearch_to_tsquery('english', ${cleaned})
        THEN ts_rank(search_vector, websearch_to_tsquery('english', ${cleaned})) ELSE 0 END AS relevance
    FROM memories
    WHERE workspace_id = ${workspaceId}::uuid
      AND (expires_at IS NULL OR expires_at > now())
      AND (search_vector @@ websearch_to_tsquery('english', ${cleaned}) OR content ILIKE ${`%${cleaned}%`})
    ORDER BY relevance DESC, importance DESC, updated_at DESC
    LIMIT ${Math.max(1, Math.min(limit, 20))}
  `;
  return rows.map((row) => mapMemory(row as Record<string, unknown>));
}

export async function listMemories(db: Database, workspaceId: string, limit = 50): Promise<MemoryRecord[]> {
  const rows = await db`
    SELECT * FROM memories
    WHERE workspace_id = ${workspaceId}::uuid AND (expires_at IS NULL OR expires_at > now())
    ORDER BY importance DESC, updated_at DESC
    LIMIT ${Math.max(1, Math.min(limit, 100))}
  `;
  return rows.map((row) => mapMemory(row as Record<string, unknown>));
}
