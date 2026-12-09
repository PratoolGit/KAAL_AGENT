import type { ProviderConfig } from "../config.js";

export interface ChatMessage {
  role: "system" | "user" | "assistant";
  content: string;
}

export interface ModelReply {
  content: string;
  providerId: string;
  providerName: string;
  model: string;
  latencyMs: number;
  inputTokens?: number;
  outputTokens?: number;
  fallbackUsed: boolean;
}

export interface RoutingOptions {
  providerOverride?: string;
  needsJson?: boolean;
  timeoutMs: number;
  maxTokens: number;
}

export function selectProviders(
  providers: ProviderConfig[],
  options: Pick<RoutingOptions, "providerOverride" | "needsJson">
): ProviderConfig[] {
  const eligible = providers.filter((provider) =>
    provider.enabled && Boolean(provider.apiKey) &&
    (!options.needsJson || provider.capabilities.includes("json"))
  );
  if (options.providerOverride) {
    const selected = eligible.find((provider) => provider.id === options.providerOverride);
    if (!selected) throw new Error(`Provider '${options.providerOverride}' is not enabled or has no configured API key.`);
    return [selected, ...eligible.filter((provider) => provider.id !== selected.id).sort((a, b) => a.priority - b.priority)];
  }
  return eligible.sort((a, b) => a.priority - b.priority);
}

function providerEndpoint(baseUrl: string): string {
  return `${baseUrl.replace(/\/+$/, "")}/chat/completions`;
}

export async function completeChat(
  providers: ProviderConfig[],
  messages: ChatMessage[],
  options: RoutingOptions
): Promise<ModelReply> {
  const candidates = selectProviders(providers, options);
  if (!candidates.length) throw new Error("No AI provider is configured. Add a provider API key on the server and restart KAAL.");

  const failures: string[] = [];
  for (let index = 0; index < candidates.length; index += 1) {
    const provider = candidates[index]!;
    const started = Date.now();
    try {
      const response = await fetch(providerEndpoint(provider.baseUrl), {
        method: "POST",
        headers: {
          authorization: `Bearer ${provider.apiKey}`,
          "content-type": "application/json"
        },
        body: JSON.stringify({
          model: provider.model,
          messages,
          max_tokens: options.maxTokens,
          ...(options.needsJson ? { response_format: { type: "json_object" } } : {})
        }),
        signal: AbortSignal.timeout(options.timeoutMs)
      });
      if (!response.ok) {
        const message = await response.text().catch(() => "");
        failures.push(`${provider.id}: HTTP ${response.status} ${message.slice(0, 240)}`);
        continue;
      }
      const payload = await response.json() as {
        choices?: Array<{ message?: { content?: string | Array<{ type?: string; text?: string }> } }>;
        usage?: { prompt_tokens?: number; completion_tokens?: number };
      };
      const raw = payload.choices?.[0]?.message?.content;
      const content = typeof raw === "string" ? raw : Array.isArray(raw) ? raw.map((part) => part.text ?? "").join("") : "";
      if (!content.trim()) {
        failures.push(`${provider.id}: empty model response`);
        continue;
      }
      return {
        content,
        providerId: provider.id,
        providerName: provider.name,
        model: provider.model,
        latencyMs: Date.now() - started,
        ...(payload.usage?.prompt_tokens !== undefined ? { inputTokens: payload.usage.prompt_tokens } : {}),
        ...(payload.usage?.completion_tokens !== undefined ? { outputTokens: payload.usage.completion_tokens } : {}),
        fallbackUsed: index > 0
      };
    } catch (error) {
      const message = error instanceof Error ? error.message : "Unknown provider error";
      failures.push(`${provider.id}: ${message.slice(0, 240)}`);
    }
  }
  throw new Error(`All configured AI providers failed. ${failures.join(" | ")}`);
}
