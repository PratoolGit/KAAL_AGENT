import postgres from "postgres";
import type { AppConfig } from "./config.js";

export function createDatabase(config: AppConfig) {
  if (!config.databaseUrl) throw new Error("DATABASE_URL is required. Run 'npm run setup' and use 'npm run dev:local', or configure an external PostgreSQL database.");
  return postgres(config.databaseUrl, {
    max: config.databasePoolMax,
    idle_timeout: 20,
    connect_timeout: 8,
    onnotice: () => undefined
  });
}

export type Database = ReturnType<typeof createDatabase>;

export async function ensureBootstrapWorkspace(db: Database, config: AppConfig): Promise<void> {
  await db.begin(async (tx) => {
    await tx\`
      INSERT INTO users (id, email, display_name)
      VALUES (\${config.ownerId}::uuid, \${config.ownerEmail}, 'KAAL Owner')
      ON CONFLICT (id) DO UPDATE SET email = EXCLUDED.email
    \`;
    await tx\`
      INSERT INTO workspaces (id, name, owner_user_id)
      VALUES (\${config.workspaceId}::uuid, 'My KAAL Workspace', \${config.ownerId}::uuid)
      ON CONFLICT (id) DO NOTHING
    \`;
    await tx\`
      INSERT INTO workspace_memberships (workspace_id, user_id, role)
      VALUES (\${config.workspaceId}::uuid, \${config.ownerId}::uuid, 'owner')
      ON CONFLICT (workspace_id, user_id) DO NOTHING
    \`;
  });
}

export async function checkDatabase(db: Database): Promise<void> {
  await db\`SELECT 1 AS ready\`;
}
