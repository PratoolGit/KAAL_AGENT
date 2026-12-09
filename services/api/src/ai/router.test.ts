import { describe, expect, it } from "vitest";
import { selectProviders } from "./router.js";
import type { ProviderConfig } from "../config.js";

const providers: ProviderConfig[] = [
  { id: "later", name: "Later", baseUrl: "https://example.com/v1", apiKeyEnv: "LATER_KEY", apiKey: "secret", model: "model-b", priority: 20, capabilities: ["text", "json"], enabled: true },
  { id: "first", name: "First", baseUrl: "https://example.com/v1", apiKeyEnv: "FIRST_KEY", apiKey: "secret", model: "model-a", priority: 10, capabilities: ["text"], enabled: true },
  { id: "disabled", name: "Disabled", baseUrl: "https://example.com/v1", apiKeyEnv: "OFF_KEY", apiKey: "secret", model: "model-c", priority: 1, capabilities: ["text", "json"], enabled: false },
  { id: "unconfigured", name: "Unconfigured", baseUrl: "https://example.com/v1", apiKeyEnv: "MISSING", model: "model-d", priority: 2, capabilities: ["text", "json"], enabled: true }
];

describe("automatic model selection", () => {
  it("orders configured providers by priority and excludes unavailable providers", () => {
    expect(selectProviders(providers, {}).map((provider) => provider.id)).toEqual(["first", "later"]);
  });
  it("filters providers by JSON capability", () => {
    expect(selectProviders(providers, { needsJson: true }).map((provider) => provider.id)).toEqual(["later"]);
  });
  it("places an explicit, configured provider first", () => {
    expect(selectProviders(providers, { providerOverride: "later" }).map((provider) => provider.id)).toEqual(["later", "first"]);
  });
});
