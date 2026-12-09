import "dotenv/config";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { createDatabase } from "./db.js";
import { loadConfig } from "./config.js";

const config = loadConfig();
const db = createDatabase(config);
const here = fileURLToPath(new URL(".", import.meta.url));
const migrationPath = resolve(here, "../migrations/001_initial.sql");

try {
  await db`CREATE TABLE IF NOT EXISTS schema_migrations (version text PRIMARY KEY, applied_at timestamptz NOT NULL DEFAULT now())`;
  const [applied] = await db`SELECT version FROM schema_migrations WHERE version = '001_initial'`;
  if (!applied) {
    await db.file(migrationPath);
    await db`INSERT INTO schema_migrations (version) VALUES ('001_initial')`;
    console.log("Applied migration 001_initial.sql");
  } else {
    console.log("Database schema is up to date.");
  }
} finally {
  await db.end({ timeout: 5 });
}
