import "dotenv/config";
import { loadConfig } from "./config.js";
import { createDatabase, ensureBootstrapWorkspace } from "./db.js";
import { buildServer } from "./server.js";

const config = loadConfig();
const db = createDatabase(config);
await ensureBootstrapWorkspace(db, config);
const app = buildServer({ config, db });

const shutdown = async (signal: string) => {
  app.log.info({ signal }, "Shutting down KAAL API");
  await app.close();
  await db.end({ timeout: 5 });
  process.exit(0);
};
process.once("SIGINT", () => void shutdown("SIGINT"));
process.once("SIGTERM", () => void shutdown("SIGTERM"));

try {
  await app.listen({ host: config.host, port: config.port });
  app.log.info({ host: config.host, port: config.port }, "KAAL API is listening");
} catch (error) {
  app.log.error({ err: error }, "KAAL API failed to start");
  await db.end({ timeout: 2 });
  process.exit(1);
}
