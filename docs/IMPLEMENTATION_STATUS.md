# KAAL Implementation Status

**Repository state:** initial implementation commit
**Release target:** KAAL Alpha
**Status legend:** `IMPLEMENTED` means code exists; `VERIFIED` requires automated or documented test evidence; `PLANNED` means not yet implemented.

## Implemented in this foundation

| Area | Status | Evidence / scope |
|---|---|---|
| Monorepo baseline | IMPLEMENTED | npm workspaces, TypeScript strict configuration, shared contracts |
| API service | IMPLEMENTED | Fastify service, health/live and health/ready |
| PostgreSQL | IMPLEMENTED | Initial relational schema and migration runner |
| Single-owner auth | IMPLEMENTED | Server-side bearer-token gate; not production OAuth |
| Chat | IMPLEMENTED | Persisted conversations/messages and model-generated response |
| Model router | IMPLEMENTED | Configured compatible providers, JSON capability filtering, priority order, fallback |
| Provider usage | IMPLEMENTED | Provider/model, tokens where available, latency, fallback flag |
| Memory | IMPLEMENTED | User-created/listed/searched/deleted; FTS and substring search |
| Task planner | IMPLEMENTED | Structured plan validation, step persistence, deterministic risk pass |
| Approval records | IMPLEMENTED | Exact action hash, expiry, decision endpoint, audit metadata |
| WhatsApp Business | IMPLEMENTED | Meta webhook verification/signature, deduplicated durable inbox, official API reply worker |
| Device pairing | IMPLEMENTED | Five-minute one-time code, stored hashes, bound capabilities, heartbeat and revocation |
| Web UI | IMPLEMENTED | React pages for chat, tasks, approvals, memory, integrations, devices, settings |
| Permission policy package | IMPLEMENTED | Grant checks, read-only checks, high-risk approval requirement, shell denial |

## Not implemented yet

- Google OAuth/OIDC, secure refreshable sessions, multi-user/workspace APIs.
- Full task execution engine, connector dispatch, checkpoint recovery, cancellation, verification evidence.
- Gmail, Calendar, Drive, Telegram, and generic integration execution.
- Isolated cloud browser worker.
- Windows local action runtime; pairing is protocol groundwork only.
- Android application.
- Voice and wake-word subsystem.
- Plugin/MCP/skills runtime and sandbox.
- Automatic memory extraction, embeddings/vector search, advanced semantic ranking.
- WebSocket event replay, streaming responses, file uploads, notification service.
- Production deployment manifests, observability dashboards, backup/restore automation, formal security review.

## Verification record

The initial commit is considered verified only for checks actually run in CI or the development environment. Record command outputs, commit SHA, workflow run URL, and any known failures here after validation. Do not mark a requirement `VERIFIED` just because a file or screen exists.
