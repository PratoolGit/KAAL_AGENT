import { createServer } from "node:http";
import { readFile, stat } from "node:fs/promises";
import { extname, join, resolve, sep } from "node:path";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";
import { once } from "node:events";
import postgres from "postgres";
import dotenv from "dotenv";

const runtimeDir = resolve(process.env.KAAL_RUNTIME_DIR ?? resolve(fileURLToPath(new URL("..", import.meta.url))));
const dataDir = resolve(process.env.KAAL_DATA_DIR ?? join(process.env.LOCALAPPDATA ?? process.cwd(), "KAAL"));
const node = process.execPath;
const apiDir = join(runtimeDir, "services", "api");
const pgliteCli = join(runtimeDir, "node_modules", "@electric-sql", "pglite-socket", "dist", "scripts", "server.js");
const webRoot = join(runtimeDir, "apps", "web", "dist");
const apiDist = join(apiDir, "dist");
const envPath = join(dataDir, ".env");

await dotenv.config({ path: envPath });
const environment = {
  ...process.env,
  NODE_ENV: "production",
  KAAL_API_HOST: "127.0.0.1",
  KAAL_API_PORT: "3001",
  KAAL_DATABASE_POOL_MAX: "1",
  KAAL_WEB_APP_URL: "http://localhost:5173",
  KAAL_ALLOWED_ORIGINS: "http://localhost:5173,http://127.0.0.1:5173,http://tauri.localhost,https://tauri.localhost,tauri://localhost",
  DATABASE_URL: "postgresql://postgres:postgres@127.0.0.1:54329/postgres?sslmode=disable"
};

await stat(webRoot);
await stat(join(apiDist, "index.js"));
await stat(envPath);

const databaseServer = spawn(node, [pgliteCli, `--db=${join(dataDir, "database")}`, "--port=54329", "--host=127.0.0.1", "--max-connections=2"], {
  cwd: runtimeDir, env: environment, stdio: "inherit", windowsHide: true
});
databaseServer.once("error", error => {
  process.stderr.write(`[KAAL] Local database failed to start: ${error.message}\\n`);
});
async function waitForDatabase() {
  const started = Date.now();
  while (Date.now() - started < 30000) {
    if (databaseServer.exitCode !== null) {
      throw new Error("Local database process exited before becoming ready.");
    }
    const sql = postgres(environment.DATABASE_URL, {
      max: 1, connect_timeout: 2, idle_timeout: 1, prepare: false
    });
    try {
      await sql`SELECT 1 AS kaal_ready`;
      await sql.end({ timeout: 2 });
      return;
    } catch {
      await sql.end({ timeout: 1 }).catch(() => undefined);
      await new Promise(resolveDelay => setTimeout(resolveDelay, 350));
    }
  }
  throw new Error("Local database did not become PostgreSQL-ready within 30 seconds.");
}
await waitForDatabase();

const children = [];
let stopping = false;
const startChild = async (name, args, cwd) => {
  const child = spawn(node, args, { cwd, env: environment, stdio: "inherit", windowsHide: true });
  children.push({ name, child });
  child.once("error", error => {
    process.stderr.write(`[KAAL] ${name} failed to start: ${error.message}\n`);
    void shutdown(1);
  });
  child.once("exit", (code, signal) => {
    if (!stopping) {
      process.stderr.write(`[KAAL] ${name} stopped unexpectedly (code ${code ?? "null"}, signal ${signal ?? "none"}).\n`);
      void shutdown(code && code !== 0 ? code : 1);
    }
  });
  return child;
};

async function runMigration() {
  const child = spawn(node, [join(apiDist, "migrate.js")], {
    cwd: dataDir, env: environment, stdio: "inherit", windowsHide: true
  });
  const [code] = await once(child, "exit");
  if (code !== 0) throw new Error("KAAL database migrations did not complete successfully.");
}

const mimeTypes = new Map([
  [".html", "text/html; charset=utf-8"], [".js", "text/javascript; charset=utf-8"],
  [".css", "text/css; charset=utf-8"], [".json", "application/json; charset=utf-8"],
  [".webmanifest", "application/manifest+json"], [".svg", "image/svg+xml"],
  [".png", "image/png"], [".ico", "image/x-icon"], [".woff", "font/woff"],
  [".woff2", "font/woff2"], [".jpg", "image/jpeg"], [".jpeg", "image/jpeg"],
  [".webp", "image/webp"], [".txt", "text/plain; charset=utf-8"]
]);
const webServer = createServer(async (request, response) => {
  try {
    const url = new URL(request.url ?? "/", "http://localhost:5173");
    const decoded = decodeURIComponent(url.pathname);
    const candidate = resolve(webRoot, `.${decoded}`);
    if (candidate !== webRoot && !candidate.startsWith(webRoot + sep)) {
      response.writeHead(403).end("Forbidden");
      return;
    }
    let file = candidate;
    try {
      const info = await stat(file);
      if (info.isDirectory()) file = join(file, "index.html");
    } catch {
      file = join(webRoot, "index.html");
    }
    const body = await readFile(file);
    response.writeHead(200, {
      "content-type": mimeTypes.get(extname(file).toLowerCase()) ?? "application/octet-stream",
      "x-content-type-options": "nosniff",
      "cache-control": file.endsWith("index.html") ? "no-cache" : "public, max-age=3600"
    });
    response.end(body);
  } catch {
    response.writeHead(404).end("Not found");
  }
});

const shutdown = async (exitCode = 0) => {
  if (stopping) return;
  stopping = true;
  for (const entry of children) {
    if (entry.child.exitCode === null) entry.child.kill("SIGTERM");
  }
  await Promise.all(children.map(async entry => {
    if (entry.child.exitCode === null) {
      await new Promise(resolveExit => {
        const timer = setTimeout(() => {
          if (entry.child.exitCode === null) entry.child.kill("SIGKILL");
          resolveExit(undefined);
        }, 5000);
        entry.child.once("exit", () => { clearTimeout(timer); resolveExit(undefined); });
      });
    }
  }));
  await new Promise(resolveClose => webServer.close(() => resolveClose(undefined)));
  if (databaseServer.exitCode === null) databaseServer.kill("SIGTERM");
  await new Promise(resolveExit => {
    if (databaseServer.exitCode !== null) resolveExit(undefined);
    else databaseServer.once("exit", () => resolveExit(undefined));
  });
  process.exitCode = exitCode;
};

process.once("SIGINT", () => void shutdown(0));
process.once("SIGTERM", () => void shutdown(0));

try {
  console.info("[KAAL] Preparing local data and running database migrations…");
  await runMigration();
  await startChild("API", [join(apiDist, "index.js")], dataDir);
  await startChild("Task worker", [join(apiDist, "worker.js")], dataDir);
  await new Promise((resolveListen, rejectListen) => {
    webServer.once("error", rejectListen);
    webServer.listen(5173, "127.0.0.1", resolveListen);
  });
  const started = Date.now();
  let ready = false;
  while (!stopping && Date.now() - started < 90000) {
    try {
      const response = await fetch("http://127.0.0.1:3001/health/live", { signal: AbortSignal.timeout(1200) });
      if (response.ok) { ready = true; break; }
    } catch { /* API is still booting. */ }
    await new Promise(resolveDelay => setTimeout(resolveDelay, 500));
  }
  if (!ready) throw new Error("KAAL API did not become ready within 90 seconds.");
  console.info("[KAAL] Desktop services are ready.");
  console.info("[KAAL] Local workspace: http://localhost:5173");
  await new Promise(resolveExit => {
    const check = setInterval(() => {
      if (stopping || children.every(item => item.child.exitCode !== null)) {
        clearInterval(check);
        resolveExit(undefined);
      }
    }, 500);
  });
} catch (error) {
  console.error("[KAAL] Desktop runtime startup failed:", error instanceof Error ? error.message : error);
  await shutdown(1);
}
