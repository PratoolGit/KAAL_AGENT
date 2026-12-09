import { z } from "zod";

const ProviderSchema = z.object({
  id: z.string().min(1),
  name: z.string().min(1),
  baseUrl: z.string().url(),
  apiKeyEnv: z.string().min(1),
  model: z.string().min(1),
  priority: z.number().int().default(100),
  capabilities: z.array(z.enum(["text", "json", "vision", "audio", "tools"])).default(["text"]),
  enabled: z.boolean().default(true)
});

export interface ProviderConfig extends z.infer<typeof ProviderSchema> {
  apiKey?: string;
}

function parseProviders(raw: string | undefined): ProviderConfig[] {
  if (!raw?.trim()) return [];
  const parsed: unknown = JSON.parse(raw);
  return z.array(ProviderSchema).parse(parsed).map((provider) => ({
    ...provider,
    apiKey: process.env[provider.apiKeyEnv]
  }));
}

function parseOrigins(raw: string | undefined): string[] {
  return (raw ?? "http://localhost:5173").split(",").map((value) => value.trim()).filter(Boolean);
}

export function loadConfig(env: NodeJS.ProcessEnv = process.env) {
  const nodeEnv = env.NODE_ENV ?? "development";
  const apiToken = env.KAAL_API_TOKEN ?? "";
  if (nodeEnv !== "test" && apiToken.length < 32) {
    throw new Error("KAAL_API_TOKEN must contain at least 32 characters. Set it in services/api/.env or the process environment.");
  }

  const providers = parseProviders(env.KAAL_PROVIDERS_JSON);
  return {
    nodeEnv,
    host: env.KAAL_API_HOST ?? "127.0.0.1",
    port: Number.parseInt(env.KAAL_API_PORT ?? "3001", 10),
    apiToken,
    ownerId: env.KAAL_OWNER_ID ?? "00000000-0000-4000-8000-000000000001",
    workspaceId: env.KAAL_WORKSPACE_ID ?? "00000000-0000-4000-8000-000000000002",
    ownerEmail: env.KAAL_OWNER_EMAIL ?? "owner@kaal.local",
    allowedOrigins: parseOrigins(env.KAAL_ALLOWED_ORIGINS),
    databaseUrl: env.DATABASE_URL ?? "",
    routingMode: (env.KAAL_ROUTING_MODE ?? "auto") as "auto" | "manual" | "hybrid",
    defaultProvider: env.KAAL_DEFAULT_PROVIDER ?? "",
    providers,
    maxModelTokens: Number.parseInt(env.KAAL_MAX_MODEL_TOKENS ?? "2048", 10),
    modelTimeoutMs: Number.parseInt(env.KAAL_MODEL_TIMEOUT_MS ?? "45000", 10),
    whatsapp: {
      verifyToken: env.KAAL_WHATSAPP_VERIFY_TOKEN ?? "",
      appSecret: env.KAAL_WHATSAPP_APP_SECRET ?? "",
      accessToken: env.KAAL_WHATSAPP_ACCESS_TOKEN ?? "",
      phoneNumberId: env.KAAL_WHATSAPP_PHONE_NUMBER_ID ?? "",
      graphVersion: env.KAAL_WHATSAPP_GRAPH_VERSION ?? "v23.0"
    }
  };
}

export type AppConfig = ReturnType<typeof loadConfig>;
