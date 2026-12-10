# KAAL Roadmap

## M1 — Foundation (started)

- [x] TypeScript monorepo and shared contracts.
- [x] Fastify API bootstrap and health endpoints.
- [x] PostgreSQL initial schema and migration runner.
- [x] CI, build, typecheck, and unit-test entry points.
- [x] Basic security baseline and structured logs.

## M2 — Cloud foundation (in progress)

- [x] Single-owner development authentication bootstrap.
- [x] Workspace-scoped PostgreSQL records.
- [x] Conversation and message persistence.
- [ ] Google OAuth / OIDC and secure session lifecycle.
- [ ] Multi-user workspace membership/role APIs.
- [ ] Managed secret encryption, object storage, and data export/deletion.

## M3 — Agent core (foundation slice)

- [x] Persistent KAAL identity prompt.
- [x] Chat history and relevant-memory retrieval.
- [x] Structured task planning and plan persistence.
- [x] Backend risk reclassification and exact-action approval records.
- [x] Allowlisted tool registry with Zod input validation and backend capability policy.
- [x] Durable task worker with leases, checkpoints, outputs, and event history.
- [x] Pause/resume/cancel controls and idempotency-bounded retries/recovery.
- [x] Exact-action approvals gate protected built-in memory writes.
- [ ] General execution sandbox and external connector dispatch.
- [ ] Broad post-action verification and WebSocket event replay.
- [ ] WebSocket event log and real-time task progress.

## M4 — Intelligence and memory (foundation slice)

- [x] Provider-independent OpenAI-compatible transport.
- [x] Automatic priority-based provider selection and fallback.
- [x] Provider usage and fallback telemetry.
- [x] User-managed long-term memory with full-text search.
- [ ] Native provider adapters, benchmark-based routing, budgets, and health scoring.
- [ ] Embedding-backed vector retrieval and memory conflict resolution.
- [ ] Configurable automatic memory extraction and retention controls.

## M5 — Web control center (foundation slice)

- [x] Dark-first React control panel.
- [x] Chat, task planning, approvals, memory, integrations, devices, settings screens.
- [ ] Streaming chat, file/image uploads, complete Activity Center, notification center.
- [ ] Google OAuth UI, profile, account lifecycle, accessibility review.

## M6 — Initial integrations

- [x] Official WhatsApp Business webhook intake and reply worker foundation.
- [ ] WhatsApp templates/status events, production onboarding, compliance review.
- [ ] Gmail, Google Calendar, Drive, Telegram, and custom REST connectors.
- [ ] OAuth scope consent, refresh, revocation, health tests, and connector contracts.

## M7 — Durable autonomy

- [x] Initial database-backed task orchestration and background worker.
- [x] Durable task events, step checkpoints, leases, retry/recovery policy, and cancellation.
- [x] Policy-aware dispatch for the three initial built-in tools.
- [ ] Scheduler for time/event-triggered tasks.
- [ ] General connector dispatch, parallel orchestration, and external outcome verification.

## M8 — Ecosystem

- [ ] Official/custom connector SDK, MCP bridge, and reusable skills.
- [ ] Community plugin manifest, sandbox, signing, review, and revocation.
- [ ] Integration Hub catalog and lifecycle controls.

## M9 — Voice

- [ ] Speech-to-text and text-to-speech providers.
- [ ] Voice selection, streaming, interruption, and opt-in wake word.

## M10 — Windows

- [x] Device pairing protocol, scoped grants, heartbeat, and revocation groundwork.
- [ ] Windows companion UX and secure execution agent.
- [ ] Approved folder, app-launch, and browser operations with local audit.
- [ ] Emergency disconnect and offline resume checks.

## M11 — Android

- [ ] React Native app, secure session storage, chat, voice, notifications, approvals.

## M12 — Hardening and release

- [ ] Security review, tenant isolation, load/recovery tests, backup/restore.
- [ ] Monitoring, deployment automation, release signing, and rollback.
- [ ] Alpha acceptance evidence and documented operational procedures.
