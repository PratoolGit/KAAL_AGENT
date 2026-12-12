import { readFile } from "node:fs/promises";
import { resolve } from "node:path";
import { PGlite } from "@electric-sql/pglite";

const root = process.cwd();
const database = await PGlite.create();
const migrations = ["001_initial", "002_execution_engine", "003_google_oauth", "004_cloud_connections", "005_database_dataset_grants"];

try {
  await database.exec("CREATE TABLE IF NOT EXISTS schema_migrations (version text PRIMARY KEY, applied_at timestamptz NOT NULL DEFAULT now());");
  for (const version of migrations) {
    const sql = await readFile(resolve(root, "services", "api", "migrations", version + ".sql"), "utf8");
    await database.exec(sql);
    await database.query("INSERT INTO schema_migrations (version) VALUES ($1)", [version]);
    console.log("PGlite migration passed: " + version);
  }
  const result = await database.query("SELECT count(*)::int AS total FROM schema_migrations");
  if (Number(result.rows[0]?.total) !== migrations.length) {
    throw new Error("Not all KAAL migrations were applied to PGlite.");
  }
  console.log("PGlite local database schema smoke test passed.");
} finally {
  await database.close();
}
