# KAAL Implementation Status

**Repository state:** database explorer + Tauri Windows desktop and installer pipeline on top of the Agent Execution Engine and Connections Hub
**Release target:** KAAL Alpha
**Status legend:** `IMPLEMENTED` means code exists; `VERIFIED` requires automated or documented test evidence; `PLANNED` means not yet implemented.

## Implemented in this foundation

| Area | Status | Evidence / scope |
|---|---|---|
| Monorepo baseline | IMPLEMENTED | npm workspaces, TypeScript strict configuration, shared contracts |
| API service | IMPLEMENTED | Fastify service, health/live and health/ready |
| PostgreSQL | IMPLEMENTED | Initial relational schema and migration runner; regular PostgreSQL remains the production/multi-user path |
| Local runtime | IMPLEMENTED | Persistent PGlite Socket local profile, migration-first launcher, and API/worker/web orchestration |
| Setup wizard | IMPLEMENTED | Generates API/encryption keys and writes provider configuration to ignored server-side `.env` |
| Single-owner auth | IMPLEMENTED | Server-side bearer-token gate; not production OAuth |
| Chat | IMPLEMENTED | Persisted conversations/messages and model-generated response |
| Model router | IMPLEMENTED | Configured compatible providers, JSON capability filtering, priority order, fallback |
| Provider usage | IMPLEMENTED | Provider/model, tokens where available, latency, fallback flag |
| Memory | IMPLEMENTED | User-created/listed/searched/deleted; FTS and substring search |
| Task planner | IMPLEMENTED | Structured plan validation, tool IDs/inputs, dependency validation, deterministic risk pass |
| Tool registry | IMPLEMENTED | Zod input schemas, capability metadata, risk/approval flags, idempotency metadata |
| Task execution worker | IMPLEMENTED | PostgreSQL row locks, leases, allowlisted tool execution, persisted outputs/checkpoints |
| Task lifecycle controls | IMPLEMENTED | Run, pause, resume, cancel, safe retry, task events |
| Task completion evidence | IMPLEMENTED | Deterministic `tasks.result` report listing successful tool steps and an explicit unverified-external-outcome caveat; shown in task details |
| Recovery policy | IMPLEMENTED | Replay only idempotent tools; ambiguous non-idempotent steps fail for manual review |
| Approval expiry | IMPLEMENTED | Expired approval blocks the step and pauses the task |
| Approval records | IMPLEMENTED | Exact action hash, expiry, decision endpoint, audit metadata |
| WhatsApp Business | IMPLEMENTED | Meta webhook verification/signature, deduplicated durable inbox, official API reply worker |
| Device pairing | IMPLEMENTED | Five-minute one-time code, stored hashes, bound capabilities, heartbeat and revocation |
| Google OAuth connection | IMPLEMENTED | Server-side auth-code flow, PKCE S256, single-use state, offline refresh, verified Google identity |
| Google credential storage | IMPLEMENTED | AES-256-GCM with workspace/account/token-purpose associated data and server-only master key |
| Cloud database vault | IMPLEMENTED | MongoDB Atlas and managed PostgreSQL URI verification; encrypted credentials, scoped metadata list/retest/delete, audit events |
| Database explorer | IMPLEMENTED | Owner-granted read-only table/collection permissions, schema discovery, bounded preview, and grant-ID-only agent tools |
| Google Drive | IMPLEMENTED | `drive.file` scope, metadata-only file search, read-only allowlisted tool; existing account needs re-consent |
| Native Windows desktop | IMPLEMENTED | Tauri 2 shell, bundled Node.js/PGlite/API/worker/web runtime, first-run app secrets, model provider configuration UI, and NSIS installer workflow |
| Native audio device discovery | IMPLEMENTED | Tauri `list_audio_devices` enumerates WASAPI inputs/outputs through `cpal` and the voice settings display them; read-only inventory with no native capture routing yet; compiled by the Windows installer workflow |
| Windows Authenticode pipeline | IMPLEMENTED | Imports a publisher PFX from GitHub Actions secrets, sets thumbprint, validates final signature; unsigned preview when no certificate is supplied |
| Gmail connector | IMPLEMENTED | Search/snippet retrieval, approval-gated draft creation and sending via fixed Gmail API endpoints |
| Calendar connector | IMPLEMENTED | Primary calendar event listing and approval-gated timed event creation |
| Web UI | IMPLEMENTED | React pages for chat, tasks, approvals, memory, integrations, devices, settings, cloud database connections, and Drive search |
| Voice subsystem foundation | IMPLEMENTED | Browser STT/TTS provider adapter registry with independently detected capabilities, session state machine, preference migration, energy-based voice activity detection, opt-in barge-in interruption, cancellable turn orchestration with timeout and retry, capability-aware provider fallback, provider/microphone selection, and live transcript; verified by unit and jsdom hook tests with fake audio devices |
| Permission policy package | IMPLEMENTED | Grant checks, read-only checks, high-risk approval requirement, shell denial |

## Not implemented yet

- Google OAuth/OIDC as the KAAL app login, secure refreshable sessions, multi-user/workspace APIs. The Google Workspace OAuth connection is a separate integration, not application login.
- General external connector dispatch and broad outcome-verification framework.
- Telegram and generic connector SDK execution. Drive metadata search is implemented through a limited `drive.file` permission; full-drive indexing and content downloads are not implemented.
- Isolated cloud browser worker.
- Windows local computer-action runtime, Windows service/background mode, code-signing certificate ownership, SmartScreen reputation accumulation, and native installer runtime verification on physical end-user Windows hardware. Device pairing remains protocol groundwork only.
- Android application.
- Genuine low-latency streaming voice provider (contracts exist, no provider ships), native Windows audio capture/routing (device discovery is implemented), wake-word activation, and guaranteed full-duplex interruption. Energy-based barge-in is implemented as a best-effort opt-in and depends on browser echo cancellation; microphone and speaker behaviour has not been verified on physical Windows hardware.
- Plugin/MCP/skills runtime and sandbox.
- Automatic memory extraction, embeddings/vector search, advanced semantic ranking.
- WebSocket event replay, streaming responses, file uploads, notification service.
- Production deployment manifests, observability dashboards, backup/restore automation, formal security review.

## Verification record

Implemented means code is present, not that the feature is production-certified. The Windows installer workflow can publish a signed artifact only when a valid publisher certificate is supplied through repository Actions secrets; the first unsigned CI artifact is not to be described as signed. Record command outputs, commit SHA, workflow run URL, and known failures here after CI. Do not mark a requirement `VERIFIED` just because a file or screen exists.
