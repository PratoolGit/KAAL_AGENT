import { randomBytes } from "node:crypto";
import { promises as fs } from "node:fs";
import { resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { createInterface } from "node:readline";
import { stdin, stdout } from "node:process";
import { parse } from "dotenv";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const quickMode = process.argv.includes("--quick");
const apiDirectory = resolve(root, "services", "api");
const envPath = resolve(apiDirectory, ".env");
await fs.mkdir(apiDirectory, { recursive: true });
await fs.mkdir(resolve(root, "data"), { recursive: true });

let env = {};
try {
  env = parse(await fs.readFile(envPath, "utf8"));
} catch {
  env = {};
}

const rl = createInterface({ input: stdin, output: stdout });
const ask = async (prompt, fallback = "") => {
  const suffix = fallback ? " [" + fallback + "]" : "";
  const answer = (await rl.question(prompt + suffix + ": ")).trim();
  return answer || fallback;
};
const yes = async (prompt, fallback = true) => {
  const answer = (await ask(prompt + (fallback ? " (Y/n)" : " (y/N)"), "")).toLowerCase();
  if (!answer) return fallback;
  return answer === "y" || answer === "yes";
};

async function askSecret(prompt) {
  if (!stdin.isTTY || typeof stdin.setRawMode !== "function") {
    stdout.write("Input masking is unavailable in this terminal. ");
    return (await rl.question(prompt + ": ")).trim();
  }
  rl.pause();
  stdout.write(prompt + ": ");
  stdin.setRawMode(true);
  stdin.resume();
  return await new Promise((resolveSecret) => {
    let value = "";
    const finish = () => {
      stdin.off("data", onData);
      stdin.setRawMode(false);
      stdout.write("\n");
      rl.resume();
      resolveSecret(value.trim());
    };
    const onData = (chunk) => {
      for (const character of chunk.toString("utf8")) {
        if (character === "\r" || character === "\n") {
          finish();
          return;
        }
        if (character === "\u0003") {
          stdout.write("\nSetup cancelled.\n");
          process.exit(130);
        }
        if (character === "\u007f" || character === "\b") {
          if (value.length) {
            value = value.slice(0, -1);
            stdout.write("\b \b");
          }
        } else if (character >= " ") {
          value += character;
          stdout.write("*");
        }
      }
    };
    stdin.on("data", onData);
  });
}

function providerPresets() {
  return [
    {
      number: "1", id: "groq", name: "Groq", baseUrl: "https://api.groq.com/openai/v1",
      apiKeyEnv: "GROQ_API_KEY", defaultModel: "openai/gpt-oss-120b",
      help: "Get a key from https://console.groq.com/keys"
    },
    {
      number: "2", id: "gemini", name: "Google Gemini",
      baseUrl: "https://generativelanguage.googleapis.com/v1beta/openai",
      apiKeyEnv: "GEMINI_API_KEY", defaultModel: "gemini-3.5-flash-lite",
      help: "Get a key from https://aistudio.google.com/apikey"
    },
    {
      number: "3", id: "nvidia", name: "NVIDIA NIM",
      baseUrl: "https://integrate.api.nvidia.com/v1",
      apiKeyEnv: "NVIDIA_API_KEY", defaultModel: "nvidia/nemotron-3.5-super-vl-120b-a12b",
      help: "Get a key from https://build.nvidia.com/"
    }
  ];
}

async function addProvider(providers) {
  console.log("\nChoose an OpenAI-compatible model provider:");
  console.log("  1) Groq (recommended quick start)");
  console.log("  2) Google Gemini");
  console.log("  3) NVIDIA NIM");
  console.log("  4) Custom OpenAI-compatible endpoint");
  const choice = await ask("Provider", "1");
  const preset = providerPresets().find((item) => item.number === choice);
  let provider;
  if (preset) {
    provider = { ...preset };
  } else if (choice === "4") {
    const name = await ask("Provider display name", "Custom provider");
    const baseUrl = await ask("Chat Completions API base URL (for example https://api.example.com/v1)");
    let parsed;
    try { parsed = new URL(baseUrl); } catch { throw new Error("The provider base URL is invalid."); }
    if (parsed.protocol !== "https:" && !["localhost", "127.0.0.1"].includes(parsed.hostname)) {
      throw new Error("Custom provider URLs must use HTTPS unless they target localhost.");
    }
    const id = (await ask("Short provider ID", "custom")).toLowerCase().replace(/[^a-z0-9_-]/g, "-");
    const apiKeyEnv = "KAAL_" + id.toUpperCase().replace(/[^A-Z0-9]/g, "_") + "_API_KEY";
    provider = { number: "4", id, name, baseUrl: baseUrl.replace(/\/+$/, ""), apiKeyEnv, defaultModel: "", help: "Use the API key issued by this provider." };
  } else {
    throw new Error("Choose 1, 2, 3, or 4.");
  }

  console.log(provider.help);
  const model = await ask("Model ID", provider.defaultModel);
  if (!model) throw new Error("A model ID is required.");
  const existingIndex = providers.findIndex((item) => item.id === provider.id);
  const apiKey = await askSecret(provider.name + " API key");
  if (!apiKey) throw new Error("A provider API key is required.");
  env[provider.apiKeyEnv] = apiKey;
  const configured = {
    id: provider.id, name: provider.name, baseUrl: provider.baseUrl,
    apiKeyEnv: provider.apiKeyEnv, model, priority: providers.length * 10 + 10,
    capabilities: ["text", "json"], enabled: true
  };
  if (existingIndex >= 0) providers[existingIndex] = { ...configured, priority: existingIndex * 10 + 10 };
  else providers.push(configured);
  console.log("  Added " + provider.name + " (" + model + ").");
}

try {
  env.NODE_ENV ??= "development";
  env.KAAL_API_HOST ??= "127.0.0.1";
  env.KAAL_API_PORT ??= "3001";
  env.KAAL_OWNER_ID ??= "00000000-0000-4000-8000-000000000001";
  env.KAAL_WORKSPACE_ID ??= "00000000-0000-4000-8000-000000000002";
  env.KAAL_OWNER_EMAIL ??= "owner@kaal.local";
  env.KAAL_ALLOWED_ORIGINS ??= "http://localhost:5173";
  env.KAAL_WEB_APP_URL ??= "http://localhost:5173";
  env.KAAL_ROUTING_MODE ??= "auto";
  env.KAAL_MAX_MODEL_TOKENS ??= "2048";
  env.KAAL_MODEL_TIMEOUT_MS ??= "45000";
  env.KAAL_GOOGLE_REDIRECT_URI ??= "http://localhost:3001/oauth/google/callback";
  env.KAAL_WHATSAPP_GRAPH_VERSION ??= "v23.0";

  if (!env.KAAL_API_TOKEN || env.KAAL_API_TOKEN.length < 32) {
    env.KAAL_API_TOKEN = randomBytes(48).toString("base64url");
  }
  if (!env.KAAL_ENCRYPTION_KEY) {
    env.KAAL_ENCRYPTION_KEY = randomBytes(32).toString("base64");
  }

  let providers = [];
  try {
    providers = env.KAAL_PROVIDERS_JSON ? JSON.parse(env.KAAL_PROVIDERS_JSON) : [];
    if (!Array.isArray(providers)) providers = [];
  } catch {
    providers = [];
  }

  if (quickMode) {
    if (!providers.length) {
      const configureGroq = await yes("Add a Groq API key now? Press Enter to skip and configure it later.", false);
      if (configureGroq) {
        const apiKey = await askSecret("Groq API key");
        if (apiKey) {
          env.GROQ_API_KEY = apiKey;
          providers.push({
            id: "groq", name: "Groq", baseUrl: "https://api.groq.com/openai/v1",
            apiKeyEnv: "GROQ_API_KEY", model: "openai/gpt-oss-120b",
            priority: 10, capabilities: ["text", "json"], enabled: true
          });
          console.log("  Groq is configured for automatic model selection.");
        } else {
          console.log("  No AI key entered. You can add one later with npm run setup.");
        }
      }
    } else {
      console.log("Existing model provider configuration has been kept.");
    }
  } else {
    if (providers.length) {
      const keep = await yes("Keep the existing model provider configuration?", true);
      if (!keep) providers = [];
    }

    const addFirst = providers.length
      ? await yes("Add another AI provider for automatic fallback?", false)
      : await yes("Configure an AI provider now?", true);
    if (addFirst) {
      await addProvider(providers);
      while (await yes("Add another provider for automatic fallback?", false)) {
        await addProvider(providers);
      }
    }
  }

  env.KAAL_PROVIDERS_JSON = JSON.stringify(providers);
  const lines = Object.entries(env)
    .filter(([, value]) => value !== undefined && value !== null)
    .map(([key, value]) => key + "=" + JSON.stringify(String(value)));
  await fs.writeFile(envPath, lines.join("\n") + "\n", { encoding: "utf8", mode: 0o600 });
  try { await fs.chmod(envPath, 0o600); } catch { /* Windows uses inherited ACLs; keep the file out of Git. */ }

  console.log("\nKAAL setup file created: services/api/.env");
  console.log("API token (paste this once into the KAAL connection dialog):\n" + env.KAAL_API_TOKEN);
  console.log("\nNext: run npm run quickstart (or use Start-KAAL.bat on Windows).");
  console.log("Local mode creates a persistent embedded database, applies migrations, and starts the API, worker, and web UI.");
  if (!providers.length) console.log("No AI provider is configured yet. Run npm run setup and add a model key before using AI features.");
  console.log("Google Workspace and WhatsApp Business remain optional integrations; configure them only when you are ready.");
} catch (error) {
  console.error(error instanceof Error ? error.message : "KAAL setup failed.");
  process.exitCode = 1;
} finally {
  rl.close();
}
