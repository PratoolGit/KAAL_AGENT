# AI engine

## Providers

| Kind | Default base URL |
| --- | --- |
| `openrouter` | `https://openrouter.ai/api/v1` |
| `openai` | `https://api.openai.com/v1` |
| `anthropic` | `https://api.anthropic.com/v1` |
| `google` | `https://generativelanguage.googleapis.com/v1beta` |
| `groq` | `https://api.groq.com/openai/v1` |
| `nvidia` | `https://integrate.api.nvidia.com/v1` |
| `openai_compatible` | user supplied |
| `local` | user supplied (llama.cpp, Ollama, LM Studio) |

Each provider implements:

```rust
async fn complete(&self, request: ChatRequest) -> Result<ChatResponse>;
async fn stream(&self, request: ChatRequest) -> Result<BoxStream<'static, Result<ChatChunk>>>;
```

`ChatChunk` is `Delta`, `Reasoning`, `ToolCall`, `Usage` or `Done`. One SSE decoder handles
split frames and CRLF for every dialect.

## Errors and retries

Errors normalize to `KaalError::{Auth, RateLimited, Timeout, Network, Provider,
InvalidInput, Unsupported}` keeping the provider message. `RateLimited`, `Timeout` and 5xx
retry with exponential backoff and jitter; auth errors never retry. Failover to the next
candidate is allowed when the router permits it.

## Catalog and discovery

`kaal_ai::catalog` seeds models per kind with context window, vision, tools, coding and
reasoning scores. `discover` calls `/models` where supported and merges results without
clobbering user edits. Health checks issue a minimal request and record latency.

## Routing

- Hard filters: enabled, required capabilities, context window, budget.
- Score: capability match × quality − cost − latency + measured success rate.
- Manual mode uses the configured default model and never overrides it silently.
- `PerformanceTracker` records latency, failures and token usage per model.

## Orchestration

`Orchestrator` fans out to several models, collects critiques and runs a judge synthesis.
Opt-in only, so ordinary turns never pay for multiple models.

## Prompt assembly

System prompt (identity, tool rules, untrusted-data rule) → budgeted memory block → recent
conversation window trimmed to the context limit → user turn.
