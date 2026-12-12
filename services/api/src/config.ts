import { z } from "zod";

const ProviderSchema = z.object({
  id: z.string().min(1), name: z.string().min(1), baseUrl: z.string().url(),
  apiKeyEnv: z.string().min(1), model: z.string().min(1),
  priority: z.number().int().default(100),
  capabilities: z.array(z.enum(["text", "json", "vision", "audio", "tools"])).default(["text"]),
  enabled: z.boolean().default(true)
});
export interface ProviderConfig extends z.infer<typeof ProviderSchema> { apiKey?: string; }
function parseProviders(raw: string | undefined, env: NodeJS.ProcessEnv): ProviderConfig[] {
  if (!raw?.trim()) return [];
  return z.array(ProviderSchema).parse(JSON.parse(raw) as unknown).map(provider => {
    const apiKey = env[provider.apiKeyEnv];
    return { ...provider, ...(apiKey ? { apiKey } : {}) };
  });
}
function parseOrigins(raw: string | undefined): string[] {
  return (raw ?? "http://localhost:5173").split(",").map(value => value.trim()).filter(Boolean);
}
function parseWebAppUrl(raw: string | undefined): string {
  const url = new URL(raw ?? "http://localhost:5173");
  if (!["http:", "https:"].includes(url.protocol)) throw new Error("KAAL_WEB_APP_URL must use HTTP or HTTPS.");
  return url.toString().replace(/\/$/, "");
}
export function loadConfig(env: NodeJS.ProcessEnv = process.env) {
  const nodeEnv = env.NODE_ENV ?? "development";
  const apiToken = env.KAAL_API_TOKEN ?? "";
  if (nodeEnv !== "test" && apiToken.length < 32) throw new Error("KAAL_API_TOKEN must contain at least 32 characters.");
  const databasePoolMax = Number.parseInt(env.KAAL_DATABASE_POOL_MAX ?? "10", 10);
  if (!Number.isInteger(databasePoolMax) || databasePoolMax < 1 || databasePoolMax > 50) {
    throw new Error("KAAL_DATABASE_POOL_MAX must be an integer between 1 and 50.");
  }
  return {
    nodeEnv, host: env.KAAL_API_HOST ?? "127.0.0.1", port: Number.parseInt(env.KAAL_API_PORT ?? "3001", 10),
    apiToken, ownerId: env.KAAL_OWNER_ID ?? "00000000-0000-4000-8000-000000000001",
    workspaceId: env.KAAL_WORKSPACE_ID ?? "00000000-0000-4000-8000-000000000002",
    ownerEmail: env.KAAL_OWNER_EMAIL ?? "owner@kaal.local", allowedOrigins: parseOrigins(env.KAAL_ALLOWED_ORIGINS),
    databaseUrl: env.DATABASE_URL ?? "", databasePoolMax,
    routingMode: (env.KAAL_ROUTING_MODE ?? "auto") as "auto" | "manual" | "hybrid",
    defaultProvider: env.KAAL_DEFAULT_PROVIDER ?? "", providers: parseProviders(env.KAAL_PROVIDERS_JSON, env),
    maxModelTokens: Number.parseInt(env.KAAL_MAX_MODEL_TOKENS ?? "2048", 10),
    modelTimeoutMs: Number.parseInt(env.KAAL_MODEL_TIMEOUT_MS ?? "45000", 10),
    google: {
      clientId: env.KAAL_GOOGLE_CLIENT_ID ?? "",
      clientSecret: env.KAAL_GOOGLE_CLIENT_SECRET ?? "",
      redirectUri: env.KAAL_GOOGLE_REDIRECT_URI ?? "http://localhost:3001/oauth/google/callback",
      encryptionKey: env.KAAL_ENCRYPTION_KEY ?? "",
      webAppUrl: parseWebAppUrl(env.KAAL_WEB_APP_URL)
    },
    whatsapp: {
      verifyToken: env.KAAL_WHATSAPP_VERIFY_TOKEN ?? "", appSecret: env.KAAL_WHATSAPP_APP_SECRET ?? "",
      accessToken: env.KAAL_WHATSAPP_ACCESS_TOKEN ?? "", phoneNumberId: env.KAAL_WHATSAPP_PHONE_NUMBER_ID ?? "",
      graphVersion: env.KAAL_WHATSAPP_GRAPH_VERSION ?? "v23.0"
    }
  };
}
export type AppConfig = ReturnType<typeof loadConfig>;
