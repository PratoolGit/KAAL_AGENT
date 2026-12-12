import { spawn } from "node:child_process";
import { access } from "node:fs/promises";
import { resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const envFile = resolve(root, "services", "api", ".env");
const nodeVersion = process.versions.node.split(".").map(Number);
const isSupportedNode = nodeVersion[0] > 22 || (nodeVersion[0] === 22 && nodeVersion[1] >= 12);
if (!isSupportedNode) {
  console.error("KAAL requires Node.js 22.12 or newer. Install the current Node.js LTS release, then run Start KAAL again.");
  process.exit(1);
}

const isWindows = process.platform === "win32";
const npmCommand = isWindows ? "npm.cmd" : "npm";

function run(command, args, options = {}) {
  return new Promise((resolveRun, rejectRun) => {
    const child = spawn(command, args, {
      cwd: root,
      stdio: "inherit",
      windowsHide: true,
      shell: isWindows,
      ...options
    });
    child.once("error", rejectRun);
    child.once("exit", code => code === 0 ? resolveRun() : rejectRun(new Error(`${command} exited with code ${code ?? 1}`)));
  });
}

async function openBrowser(url) {
  if (isWindows) {
    const child = spawn("cmd.exe", ["/c", "start", "", url], { detached: true, stdio: "ignore", windowsHide: true });
    child.unref();
  } else if (process.platform === "darwin") {
    const child = spawn("open", [url], { detached: true, stdio: "ignore" });
    child.unref();
  } else {
    const child = spawn("xdg-open", [url], { detached: true, stdio: "ignore" });
    child.unref();
  }
}

try {
  try {
    await access(resolve(root, "node_modules"));
  } catch {
    console.log("Installing KAAL dependencies for the first run...");
    await run(npmCommand, ["install"]);
  }

  try {
    await access(envFile);
  } catch {
    console.log("First-run setup: KAAL will generate local security keys and optionally configure Groq.");
    await run(process.execPath, [resolve(root, "scripts", "setup.mjs"), "--quick"]);
  }

  console.log("\nStarting KAAL's local database, API, worker, and desktop web workspace...");
  const child = spawn(npmCommand, ["run", "dev:local"], {
    cwd: root,
    stdio: "inherit",
    windowsHide: true,
    shell: isWindows
  });
  let stopped = false;
  const stop = () => {
    if (stopped) return;
    stopped = true;
    if (child.exitCode === null) child.kill("SIGTERM");
  };
  process.once("SIGINT", stop);
  process.once("SIGTERM", stop);

  const startedAt = Date.now();
  let ready = false;
  while (!stopped && Date.now() - startedAt < 90000) {
    if (child.exitCode !== null) throw new Error("KAAL services stopped before becoming ready. Review the service output above.");
    try {
      const [api, web] = await Promise.all([
        fetch("http://127.0.0.1:3001/health/live", { signal: AbortSignal.timeout(1500) }),
        fetch("http://127.0.0.1:5173", { signal: AbortSignal.timeout(1500) })
      ]);
      if (api.ok && web.ok) { ready = true; break; }
    } catch {
      await new Promise(resolveDelay => setTimeout(resolveDelay, 700));
    }
  }
  if (!ready && !stopped) throw new Error("KAAL did not become ready. Check the output above and your firewall/network settings.");
  if (ready) {
    console.log("\nKAAL is ready at http://localhost:5173");
    console.log("Install it as a desktop app from your browser's app/install menu for a standalone window.");
    await openBrowser("http://localhost:5173");
  }
  await new Promise((resolveExit, rejectExit) => {
    child.once("error", rejectExit);
    child.once("exit", code => resolveExit(code));
  });
} catch (error) {
  console.error(error instanceof Error ? error.message : "Unable to start KAAL.");
  process.exitCode = 1;
}
