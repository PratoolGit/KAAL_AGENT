import { spawn } from "node:child_process";
import { resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const apiDirectory = resolve(root, "services", "api");
const webDirectory = resolve(root, "apps", "web");
const tsxCli = resolve(root, "node_modules", "tsx", "dist", "cli.mjs");
const viteCli = resolve(root, "node_modules", "vite", "bin", "vite.js");
const environment = { ...process.env, KAAL_DATABASE_POOL_MAX: "1" };

if (!environment.DATABASE_URL) {
  console.error("The embedded database URL was not provided by the PGlite launcher.");
  process.exit(1);
}

function runMigration() {
  return new Promise((resolveResult) => {
    const child = spawn(process.execPath, [tsxCli, "src/migrate.ts"], {
      cwd: apiDirectory, env: environment, stdio: "inherit", windowsHide: true
    });
    child.once("error", (error) => resolveResult({ code: 1, error }));
    child.once("exit", (code, signal) => resolveResult({ code: code ?? 1, signal }));
  });
}

console.log("Preparing the local KAAL database and applying migrations...");
const migration = await runMigration();
if (migration.code !== 0) {
  console.error("Database migration failed. Check the error above; existing data was not reset.");
  process.exit(migration.code);
}

console.log("Starting KAAL API, task worker, and web application...");
const definitions = [
  {
    name: "KAAL API",
    cwd: apiDirectory,
    args: [tsxCli, "watch", "src/index.ts"]
  },
  {
    name: "KAAL worker",
    cwd: apiDirectory,
    args: [tsxCli, "src/worker.ts"]
  },
  {
    name: "KAAL web",
    cwd: webDirectory,
    args: [viteCli]
  }
];

const children = definitions.map((definition) => {
  console.log("Starting " + definition.name + "...");
  const child = spawn(process.execPath, definition.args, {
    cwd: definition.cwd, env: environment, stdio: "inherit", windowsHide: true
  });
  child.on("error", (error) => {
    console.error(definition.name + " failed to start: " + error.message);
  });
  return child;
});

let stopping = false;
let requestedExitCode = 0;
const shutdown = (exitCode) => {
  if (stopping) return;
  stopping = true;
  requestedExitCode = exitCode;
  for (const child of children) {
    if (child.exitCode === null && !child.killed) child.kill("SIGTERM");
  }
};

process.once("SIGINT", () => shutdown(0));
process.once("SIGTERM", () => shutdown(0));

const exits = children.map((child, index) => new Promise((resolveExit) => {
  child.once("error", (error) => {
    if (!stopping) shutdown(1);
    resolveExit({ index, code: 1, error });
  });
  child.once("exit", (code, signal) => {
    if (!stopping) shutdown(code === 0 ? 0 : (code ?? 1));
    resolveExit({ index, code: code ?? 1, signal });
  });
}));

await Promise.all(exits);
process.exitCode = requestedExitCode;
console.log("KAAL local services stopped.");
