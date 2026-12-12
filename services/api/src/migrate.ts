import "dotenv/config";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { createDatabase } from "./db.js";
import { loadConfig } from "./config.js";

const config = loadConfig();
const db = createDatabase(config);
const here = fileURLToPath(new URL(".", import.meta.url));
const migrations = ["001_initial", "002_execution_engine", "003_google_oauth", "004_cloud_connections", "005_database_dataset_grants"];

try {
  await db`CREATE TABLE IF NOT EXISTS schema_migrations (version text PRIMARY KEY, applied_at timestamptz NOT NULL DEFAULT now())`;
  for (const version of migrations) {
    const [applied] = await db`SELECT version FROM schema_migrations WHERE version = ${version}`;
    if (applied) {
      console.info(`Skipping already-applied migration ${version}.`);
      continue;
    }
    await db.file(resolve(here, `../migrations/${version}.sql`));
    await db`INSERT INTO schema_migrations (version) VALUES (${version})`;
    console.info(`Applied migration ${version}.`);
  }
} finally {
  await db.end({ timeout: 5 });
}
