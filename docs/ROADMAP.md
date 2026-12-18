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
- [x] Google OAuth 2.0 service authorization with PKCE, short-lived state, offline refresh and verified Google account identity.
- [ ] Google OAuth/OIDC as KAAL's own login, secure session lifecycle and multi-user identity.
- [ ] Multi-user workspace membership/role APIs.
- [x] Environment-managed AES-256-GCM encryption for Google OAuth access/refresh tokens.
- [ ] Managed KMS/HSM key lifecycle, object storage, and data export/deletion.

## M3 — Agent core (foundation slice)

- [x] Persistent KAAL identity prompt.
- [x] Chat history and relevant-memory retrieval.
- [x] Structured task planning and plan persistence.
- [x] Backend risk reclassification and exact-action approval records.
- [x] Allowlisted tool registry with Zod input validation and backend capability policy.
- [x] Durable task worker with leases, checkpoints, outputs, and event history.
- [x] Pause/resume/cancel controls and idempotency-bounded retries/recovery.
- [x] Exact-action approvals gate protected built-in memory writes.
- [x] Fixed Gmail and Google Calendar connector dispatch through the allowlisted tool registry.
- [x] Read-only Google Drive metadata search gated by the limited `drive.file` OAuth scope.
- [x] Cloud database connection catalog for MongoDB Atlas and managed PostgreSQL-compatible providers; verify-only connection tests and encrypted credential vault.
- [x] Explicit per-database schema/table/collection discovery and owner-granted read-only previews.
- [x] Bounded database read-only agent tools that accept grant IDs, not raw SQL or arbitrary MongoDB filters.
- [ ] Database write capabilities with separate permissions and exact-action approval.
- [ ] General execution sandbox and external connector SDK.
- [ ] Broad post-action verification and WebSocket event replay.

## M4 — Advanced agent intelligence (implemented foundation)

- [x] Retrieve objective-relevant, unexpired long-term memories before task planning.
- [x] Run an independent model review to improve step decomposition, coverage, and dependencies before persisting a plan.
- [x] Retain the first draft safely when the review pass is unavailable; never fail open on tool access.
- [x] Deterministically revalidate dependency graphs, registered tool IDs, tool input schemas, risk, and approval requirements after review.
- [ ] Dynamic replanning after verified step outcomes or recoverable failures.
- [x] Persist deterministic completion evidence and display it in task details, with explicit limits on what the evidence proves.
- [ ] Tool-specific external outcome verifiers and final completion claims grounded in verified external state.
- [ ] User-editable autonomy, memory retrieval, and review-depth controls.

## M5 — Intelligence and memory (foundation slice)

- [x] Provider-independent OpenAI-compatible transport.
- [x] Automatic priority-based provider selection and fallback.
- [x] Provider usage and fallback telemetry.
- [x] User-managed long-term memory with full-text search.
- [ ] Native provider adapters, benchmark-based routing, budgets, and health scoring.
- [ ] Embedding-backed vector retrieval and memory conflict resolution.
- [ ] Configurable automatic memory extraction and retention controls.

## M6 — Web control center (foundation slice)

- [x] Dark-first React control panel.
- [x] Chat, task planning, approvals, memory, integrations, devices, settings screens.
- [ ] Streaming chat, file/image uploads, complete Activity Center, notification center.
- [ ] Google OAuth UI, profile, account lifecycle, accessibility review.

## M7 — Initial integrations

- [x] Official WhatsApp Business webhook intake and reply worker foundation.
- [ ] WhatsApp templates/status events, production onboarding, compliance review.
- [x] Google Workspace OAuth connection with encrypted credentials and token refresh.
- [x] Gmail search, approval-gated draft creation and approval-gated sending.
- [x] Google Calendar event listing and approval-gated event creation.
- [x] Drive file metadata search with incremental OAuth re-consent.
- [ ] Telegram, custom REST connectors, and generic connector health framework.

## M8 — Durable autonomy

- [x] Initial database-backed task orchestration and background worker.
- [x] Durable task events, step checkpoints, leases, retry/recovery policy, and cancellation.
- [x] Policy-aware dispatch for the registered built-in tools.
- [ ] Scheduler for time/event-triggered tasks.
- [ ] General connector dispatch, parallel orchestration, and external outcome verification.

## M9 — Ecosystem

- [ ] Official/custom connector SDK, MCP bridge, and reusable skills.
- [ ] Community plugin manifest, sandbox, signing, review, and revocation.
- [ ] Integration Hub catalog and lifecycle controls.

## M10 — Voice

- [x] Browser-native speech-to-text and system text-to-speech baseline.
- [x] Voice provider adapter contracts and registry with independent STT/TTS capability detection.
- [x] Deterministic voice session state machine for push-to-talk and half-duplex live talk.
- [x] Persistent, validated voice preferences with migration from the initial voice UI keys.
- [x] Capability-aware provider selection with automatic fallback.
- [ ] Genuine low-latency streaming audio provider and server-side session orchestration.
- [x] Native Windows audio-device discovery in the desktop shell (read-only inventory).
- [ ] Native audio capture/routing and microphone selection.
- [x] Energy-based voice activity detection, opt-in barge-in interruption, and automatic listening resumption.
- [ ] Wake-word activation and guaranteed full-duplex streaming interruption.

## M11 — Windows

- [x] Device pairing protocol, scoped grants, heartbeat, and revocation groundwork.
- [x] Fast Windows launcher for local services, first-run configuration, service health checks, and auto-open.
- [x] Installable PWA shell for a standalone app window.
- [x] Native Tauri desktop shell with bundled Node runtime, PGlite, API, worker, and web UI.
- [x] NSIS `.exe` installer build workflow and conditional Authenticode certificate import/signature verification.
- [ ] Publisher certificate provisioning and end-user SmartScreen reputation; sign-ready workflow must be supplied a trusted certificate.
- [ ] Windows service/background mode and local action runtime.
- [ ] Windows companion UX and secure execution agent.
- [ ] Approved folder, app-launch, and browser operations with local audit.
- [ ] Emergency disconnect and offline resume checks.

## M12 — Android

- [ ] React Native app, secure session storage, chat, voice, notifications, approvals.

## M13 — Hardening and release

- [ ] Security review, tenant isolation, load/recovery tests, backup/restore.
- [ ] Monitoring, deployment automation, release signing, and rollback.
- [ ] Alpha acceptance evidence and documented operational procedures.
