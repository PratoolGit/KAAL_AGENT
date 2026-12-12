# KAAL Architecture — Foundation

## Architecture intent

KAAL is a hybrid personal-assistant platform. The cloud control plane owns identity, workspace policy, conversations, model routing, memory, durable task state, integration credentials, events, and audit history. Cloud browser workers and paired local devices are separate execution trust boundaries.

## Current repository layout

```text
apps/web/                 React + Vite control panel
services/api/             Fastify HTTP API, AI routing, memory, planning, Google + cloud database + WhatsApp connectors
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
6. The planner retrieves objective-relevant saved memories, generates a structured draft, and requests an independent read-only model review. The backend validates dependency graphs, registered tools, exact input schemas, and then independently recalculates risk and approval before persisting the task and steps. If review is unavailable, the validated first draft is retained.
7. Google OAuth uses a short-lived one-time state, PKCE S256 verifier, offline access, verified account identity, and exact redirect URI; tokens remain server-side.
8. Approval decisions are bound to the current action hash and written to the audit event table.
9. A background worker claims eligible tool steps with PostgreSQL row locks and leases, revalidates capability grants and exact approval, executes the registered tool, persists output/checkpoints, and appends an event.

## Model router

Provider adapters currently share the OpenAI Chat Completions-compatible transport. Each provider descriptor declares an ID, name, base URL, API-key environment variable, model, priority, and capabilities. Secrets are loaded by the API process and are never included in public status responses.

Automatic selection currently uses enabled/configured state, required JSON capability, and administrator-defined priority. Latency/cost learning, model benchmarks, provider health scoring, context-window optimization, and multimodal routing are planned refinements; the present priority router must not be described as a complete adaptive model optimizer.

Fallback is limited to generation requests, which are read-only. The router does not retry side-effecting tool calls. It records the selected provider/model, latency, token usage when returned, and whether fallback occurred.

## Memory

PostgreSQL stores structured memories with workspace and user ownership, category, provenance, importance, expiry, and timestamps. A generated `tsvector` plus GIN index provides full-text search, with substring fallback. Retrieved memories are injected into the assistant system context. Memory is not automatically extracted from arbitrary conversations in this release; users create and delete persistent memories explicitly.

## Task and approval lifecycle

Planning is context-aware: KAAL searches the workspace's unexpired memories against the objective and passes up to eight bounded entries to the planning model as structured factual context. Memory content is treated as untrusted data, never instructions. A second read-only model pass independently reviews objective coverage, decomposition, ordering, and dependencies. The backend revalidates the reviewed dependency graph and every registered tool input, then recomputes risk and approval requirements. If the review call or its output validation fails, the first valid draft is retained and flagged in the plan limitations; review failure cannot expand tool access or weaken approvals.

The planner persists a task and one or more ordered steps. Server-side risk rules are applied in addition to model-supplied risk. High-risk actions create pending approvals. Approval decisions must include the exact action hash returned by the server. If the stored proposal hash no longer matches the current step hash, the decision is rejected.

This release executes a deliberately small allowlist of built-in tools: `memory.search`, `task.list`, `memory.save`, `gmail.search`, `gmail.create_draft`, `gmail.send`, `calendar.list_events`, `calendar.create_event`, and scoped `drive.search_files` when Google Drive access is granted. Read/search tools are read-only and idempotent; all writes require exact-action approval. Planner output is checked against Zod input schemas and unknown or unconnected tool IDs are rejected. The worker persists leases, step attempts, checkpoints, outputs, and event history. It supports pause/resume/cancel/retry controls, approval expiry, and recovery that only replays idempotent tools. Gmail and Calendar calls are fixed endpoint adapters, not generic URL execution. Browser automation, Windows actions, and broad outcome verification remain future milestones.

## Google Workspace integration

Google Workspace is linked through server-side OAuth 2.0 authorization-code flow with PKCE S256, a random ten-minute state stored as a hash, offline access, consent, and OpenID Connect userinfo verification. The callback is public but state-bound and single-use. Google access and refresh tokens are encrypted at rest with AES-256-GCM; associated data binds each ciphertext to its workspace, Google account, and token purpose. A separate `KAAL_ENCRYPTION_KEY` is required and must be managed as a server secret. Access tokens refresh server-side and refresh-token rotation is stored. Disconnect attempts Google revocation and clears local ciphertext even if the remote revoke endpoint is unavailable.

The connector layer exposes fixed Gmail, Calendar, and Drive REST operations. Gmail search returns message headers/snippets; draft creation and send are separate approval-gated tools. Calendar event listing is read-only; event creation is approval-gated, uses the primary calendar, and does not add guests. Drive search uses only the `drive.file` scope and returns metadata/links, not file content or a full-drive index. Existing Google connections must reauthorize to grant the Drive scope. No generic user-supplied URL is forwarded to Google.

## Cloud database connections

The Connections Hub keeps remote database credentials separate from the KAAL application database. The initial adapter catalogue includes MongoDB Atlas through the MongoDB Node driver and managed PostgreSQL-compatible endpoints (Supabase, Neon, Railway, Render, Amazon RDS for PostgreSQL, Azure Database for PostgreSQL, CockroachDB, Aiven, and a custom PostgreSQL endpoint).

A connection URI is validated and tested with a bounded, read-only ping before storage. The encrypted URI uses AES-256-GCM with workspace- and connection-specific associated data and the server-side integration encryption key. List APIs return only connection IDs, provider names, display labels, host/database metadata, status, and test timestamps. Retest decrypts the secret only inside the API process; delete removes the saved ciphertext. Create/delete operations are audited.

The current PostgreSQL adapter requires TLS and checks public DNS resolution to block local/private targets before connecting. MongoDB URLs are limited to Atlas SRV hosts. These protections do not replace deployment egress controls: production operators should restrict outbound network destinations and Atlas IP allowlists. Provider-specific IAM-only authentication, custom CA chains, and private VPC peering are not in this slice.

A saved database connection is not an executable agent tool. This release does not enumerate schemas, collections, or data, and it does not execute arbitrary SQL, MongoDB filters, or writes. The owner-granted dataset permission system must be implemented before exposing query tools to the planner.

## Durable task execution

The task worker claims one eligible step using `FOR UPDATE SKIP LOCKED`, checks dependencies, validates the registered tool input, rechecks the server-side capability policy, and confirms an unexpired approval when required. Step output and checkpoint metadata are persisted in PostgreSQL, with lifecycle events in `task_step_events`. Task state is recalculated after each step. A plan containing unsupported/manual steps pauses when the executable subset finishes.

Each running step has a lease and bounded attempt count. On worker startup, interrupted idempotent tools may be safely requeued if their attempt budget remains. Non-idempotent or exhausted steps are marked failed with an ambiguous-outcome code; they are not blindly repeated. Approval expiry blocks its step and pauses the task. This is durable task state and bounded tool execution, not yet a general-purpose external action engine.

## Local all-in-one profile

The repository provides a guided local profile for a single owner. `npm run setup` generates the API token and encryption key and writes provider credentials to the ignored server-side `services/api/.env` file. `npm run dev:local` launches a persistent PGlite database through the PGlite Socket PostgreSQL wire-protocol adapter, applies the existing SQL migrations, and starts the API, worker, and web UI together.

The local database stores data under `data/kaal` and listens only on `127.0.0.1`. The API and worker use a one-connection pool each in this profile. No application table or connector is removed; the local profile uses the same migrations and service code. PGlite Socket documents that its multiplexing layer does not guarantee every normal multi-client PostgreSQL use case. Therefore this local convenience profile is not the recommended backing store for internet-facing or multi-user production deployments. Those deployments must continue to use a regular PostgreSQL server through `DATABASE_URL`.

Provider API keys remain server-side. At least one AI provider key is needed for AI chat and planning. Google Workspace and WhatsApp Business still require their official external credentials, consent, and account setup; the wizard makes these optional until the owner chooses to enable them.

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
