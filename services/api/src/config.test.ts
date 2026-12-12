import { describe, expect, it } from "vitest";
import { loadConfig } from "./config.js";

describe("runtime configuration", () => {
  it("loads provider secrets from the supplied environment", () => {
    const config = loadConfig({
      NODE_ENV: "test",
      GROQ_API_KEY: "local-test-key",
      KAAL_PROVIDERS_JSON: JSON.stringify([{
        id: "groq", name: "Groq", baseUrl: "https://api.groq.com/openai/v1",
        apiKeyEnv: "GROQ_API_KEY", model: "openai/gpt-oss-120b",
        capabilities: ["text", "json"]
      }])
    });
    expect(config.providers[0]?.apiKey).toBe("local-test-key");
    expect(config.databasePoolMax).toBe(10);
  });

  it("supports a small connection pool for the embedded local database", () => {
    const config = loadConfig({ NODE_ENV: "test", KAAL_DATABASE_POOL_MAX: "1" });
    expect(config.databasePoolMax).toBe(1);
  });

  it("rejects invalid pool sizes instead of silently accepting them", () => {
    expect(() => loadConfig({ NODE_ENV: "test", KAAL_DATABASE_POOL_MAX: "0" })).toThrow(/between 1 and 50/);
    expect(() => loadConfig({ NODE_ENV: "test", KAAL_DATABASE_POOL_MAX: "not-a-number" })).toThrow(/between 1 and 50/);
  });
});
