# KAAL Architecture — Foundation

## Architecture intent

KAAL is a hybrid personal-assistant platform. The cloud control plane owns identity, workspace policy, conversations, model routing, memory, durable task state, integration credentials, events, and audit history. Cloud browser workers and paired local devices are separate execution trust boundaries.

## Current repository layout

```text
apps/web/                 React + Vite control panel
services/api/             Fastify HTTP API, AI routing, memory, planning, WhatsApp intake
services/api/migrations/  PostgreSQL schema
packages/contracts/       Shared task, memory, risk, and provider contracts
packages/tool-engine/     Backend capability and approval policy
services/api/src/worker.ts   Durable task-step and WhatsApp inbox worker
 docs/                    SRS, architecture, security, roadmap, status
```

## Request flow

1. The web client sends a workspace API token to the Fastify API.
2. API authentication resolves the owner and workspace from server configuration; caller-supplied workspace IDs are not trusted.
3. The agent service reads recent conversation history and relevant workspace memories.
4. The model router selects a configured compatible provider, performs a completion, and falls back to another configured provider on failure.
5. Messages and provider-usage metadata are persisted in PostgreSQL.
6. The task planner asks a model for a structured plan, validates its output, applies backend risk classification, persists the task and steps, and creates approval records for high-risk steps.
7. Approval decisions are bound to the current action hash and written to the audit event table.
8. A background worker claims eligible tool steps with PostgreSQL row locks and leases, revalidates capability grants, executes the registered tool, persists output/checkpoints, and appends an event.

## Model router

Provider adapters currently share the OpenAI Chat Completions-compatible transport. Each provider descriptor declares an ID, name, base URL, API-key environment variable, model, priority, and capabilities. Secrets are loaded by the API process and are never included in public status responses.

Automatic selection currently uses enabled/configured state, required JSON capability, and administrator-defined priority. Latency/cost learning, model benchmarks, provider health scoring, context-window optimization, and multimodal routing are planned refinements; the present priority router must not be described as a complete adaptive model optimizer.

Fallback is limited to generation requests, which are read-only. The router does not retry side-effecting tool calls. It records the selected provider/model, latency, token usage when returned, and whether fallback occurred.

## Memory

PostgreSQL stores structured memories with workspace and user ownership, category, provenance, importance, expiry, and timestamps. A generated `tsvector` plus GIN index provides full-text search, with substring fallback. Retrieved memories are injected into the assistant system context. Memory is not automatically extracted from arbitrary conversations in this release; users create and delete persistent memories explicitly.

## Task and approval lifecycle

The planner persists a task and one or more ordered steps. Server-side risk rules are applied in addition to model-supplied risk. High-risk actions create pending approvals. Approval decisions must include the exact action hash returned by the server. If the stored proposal hash no longer matches the current step hash, the decision is rejected.

This release now executes a deliberately small allowlist of built-in tools: `memory.search`, `task.list`, and `memory.save`. The first two are read-only/idempotent; persistent memory writes require an exact-action approval. Planner output is checked against Zod input schemas and unknown tool IDs are rejected. The worker persists leases, step attempts, checkpoints, outputs, and event history. It supports pause/resume/cancel/retry controls, approval expiry, and recovery that only replays idempotent tools. Arbitrary connector dispatch, browser automation, Windows actions, external side effects, and broad outcome verification remain future milestones.

## Durable task execution

The task worker claims one eligible step using `FOR UPDATE SKIP LOCKED`, checks dependencies, validates the registered tool input, rechecks the server-side capability policy, and confirms an unexpired approval when required. Step output and checkpoint metadata are persisted in PostgreSQL, with lifecycle events in `task_step_events`. Task state is recalculated after each step. A plan containing unsupported/manual steps pauses when the executable subset finishes.

Each running step has a lease and bounded attempt count. On worker startup, interrupted idempotent tools may be safely requeued if their attempt budget remains. Non-idempotent or exhausted steps are marked failed with an ambiguous-outcome code; they are not blindly repeated. Approval expiry blocks its step and pauses the task. This is durable task state and bounded tool execution, not yet a general-purpose external action engine.

## Hybrid execution

A pairing-code protocol has been added:

- The authenticated owner creates a short-lived pairing code with an explicit capability grant list.
- The code is stored as a hash and expires after five minutes.
- The companion submits the one-time code and device metadata.
- The API transfers only the originally granted capabilities and returns a device token once.
- Only the token hash is stored; the companion can send heartbeats and the owner can revoke the device.

The actual Windows file/application/browser action runtime and cloud Playwright worker are not yet implemented. Remote shell execution is denied by the current tool policy.

## WhatsApp Business

The webhook supports Meta's official verification challenge and HMAC signature validation against the raw request body. Inbound text messages are deduplicated using the provider message ID and queued in PostgreSQL. A separate worker maps known sender IDs to a workspace contact, stores the message, invokes KAAL, and sends a reply using the official Graph API. Unknown senders are ignored. Ambiguous send timeouts are not automatically retried to avoid duplicate outbound messages.

## Trust boundaries

- The browser client is untrusted.
- Model output is untrusted and cannot grant itself tools or permissions.
- Web content and integration payloads are untrusted data.
- Cloud browser workers must be isolated by workspace and task.
- Local device credentials are revocable and separate from workspace API tokens.
- Community plugins must eventually run in a restricted sandbox and receive brokered, scoped capabilities only.
