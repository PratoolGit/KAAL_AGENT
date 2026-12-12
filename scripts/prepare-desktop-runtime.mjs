import { cp, mkdir, rm, writeFile, copyFile, stat } from "node:fs/promises";
import { resolve, join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const source = resolve(root, "apps", "desktop", "src-tauri", "resources", "runtime");
const isWindows = process.platform === "win32";
if (!isWindows) {
  throw new Error("The native Windows runtime package must be prepared on Windows.");
}
await rm(source, { recursive: true, force: true });
await mkdir(source, { recursive: true });

const runtimePackage = {
  name: "kaal-desktop-runtime",
  private: true,
  type: "module",
  dependencies: {
    "@electric-sql/pglite": "^0.6.3",
    "@electric-sql/pglite-socket": "^0.3.3",
    "@fastify/cors": "^11.4.3",
    "@fastify/helmet": "^13.2.1",
    "@fastify/rate-limit": "^11.3.0",
    dotenv: "^17.2.3",
    fastify: "^5.12.8",
    mongodb: "^7.10.0",
    postgres: "^3.4.7",
    zod: "^4.1.12"
  }
};
await writeFile(join(source, "package.json"), JSON.stringify(runtimePackage, null, 2) + "\n", "utf8");
const npm = spawnSync("npm.cmd", ["install", "--omit=dev", "--no-audit", "--no-fund", "--no-package-lock", "--prefix", source], {
  cwd: root, stdio: "inherit", windowsHide: true, shell: true
});
if (npm.status !== 0) throw new Error("Could not install the packaged KAAL runtime dependencies.");

await copyFile(process.execPath, join(source, "node.exe"));
const nodeInstallDir = dirname(process.execPath);
for (const licenseName of ["LICENSE", "LICENSE.txt"]) {
  try {
    await copyFile(join(nodeInstallDir, licenseName), join(source, `NODE-${licenseName}`));
  } catch {
    // Node distributions vary in the exact license filename; the binary is still included.
  }
}
await mkdir(join(source, "services", "api"), { recursive: true });
await cp(resolve(root, "services", "api", "dist"), join(source, "services", "api", "dist"), { recursive: true });
await cp(resolve(root, "services", "api", "migrations"), join(source, "services", "api", "migrations"), { recursive: true });
await mkdir(join(source, "apps", "web"), { recursive: true });
await cp(resolve(root, "apps", "web", "dist"), join(source, "apps", "web", "dist"), { recursive: true });
await mkdir(join(source, "packages", "contracts"), { recursive: true });
await cp(resolve(root, "packages", "contracts", "dist"), join(source, "packages", "contracts", "dist"), { recursive: true });
await copyFile(resolve(root, "packages", "contracts", "package.json"), join(source, "packages", "contracts", "package.json"));
await mkdir(join(source, "packages", "tool-engine"), { recursive: true });
await cp(resolve(root, "packages", "tool-engine", "dist"), join(source, "packages", "tool-engine", "dist"), { recursive: true });
await copyFile(resolve(root, "packages", "tool-engine", "package.json"), join(source, "packages", "tool-engine", "package.json"));
await mkdir(join(source, "node_modules", "@kaal"), { recursive: true });
await cp(join(source, "packages", "contracts"), join(source, "node_modules", "@kaal", "contracts"), { recursive: true });
await cp(join(source, "packages", "tool-engine"), join(source, "node_modules", "@kaal", "tool-engine"), { recursive: true });
await mkdir(join(source, "scripts"), { recursive: true });
await copyFile(resolve(root, "scripts", "desktop-runtime.mjs"), join(source, "scripts", "desktop-runtime.mjs"));

const checkFiles = [
  join(source, "node.exe"),
  join(source, "node_modules", "@electric-sql", "pglite", "package.json"),
  join(source, "node_modules", "@electric-sql", "pglite-socket", "dist", "scripts", "server.js"),
  join(source, "node_modules", "mongodb", "package.json"),
  join(source, "node_modules", "postgres", "package.json"),
  join(source, "services", "api", "dist", "index.js"),
  join(source, "services", "api", "migrations", "005_database_dataset_grants.sql"),
  join(source, "apps", "web", "dist", "index.html"),
  join(source, "scripts", "desktop-runtime.mjs")
];
for (const file of checkFiles) await stat(file);
console.log("KAAL packaged Windows runtime prepared successfully.");
