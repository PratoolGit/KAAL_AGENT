# KAAL Database Model — Initial PostgreSQL Schema

## Tables

| Table | Purpose |
|---|---|
| `users` | KAAL account identities |
| `workspaces` | Tenant boundary and owner |
| `workspace_memberships` | Role membership (owner/member) |
| `conversations` | Persistent chat threads and channel identifiers |
| `messages` | User, assistant, and tool messages |
| `google_oauth_states` | Hashed short-lived OAuth state, PKCE verifier, owner/workspace binding and expiry |
| `oauth_connections` | Google account identity, granted scopes, encrypted access/refresh tokens and connection lifecycle |
| `memories` | Structured user-controlled long-term memory plus FTS vector |
| `tasks` | Durable objectives, plan, state, and result |
| `task_steps` | Ordered steps, dependencies, risk, environment, action hash |
| `approvals` | Exact-action approval request and decision |
| `provider_usage` | Model/provider usage, latency, and fallback telemetry |
| `whatsapp_contacts` | Explicit sender-to-workspace/user mapping |
| `whatsapp_inbox` | Idempotent inbound Meta message queue |
| `devices` | Paired device token hash and granted capabilities |
| `device_pairing_codes` | Short-lived hashed pairing codes and fixed grants |
| `audit_events` | Workspace-scoped security and lifecycle events |

## Tenant isolation

Every user-owned resource contains a `workspace_id` directly or is related to a workspace-scoped parent. API code resolves the workspace from trusted server-side authentication and includes it in data access predicates. PostgreSQL row-level security is a planned defense-in-depth layer for multi-user production environments.

## Retention and deletion

Memory supports per-record expiry. Conversations, tasks, webhook events, usage, device history, and audit retention require explicit product policy before production. Account export/deletion cascades and legal/security retention exceptions remain unimplemented.

## Migration discipline

`services/api/migrations/001_initial.sql` is the initial schema. `002_execution_engine.sql` adds leases/checkpoints/events. `003_google_oauth.sql` adds short-lived Google OAuth state and encrypted token connections. `npm run db:migrate` applies numbered migrations once and records their version in `schema_migrations`. Future schema changes must be additive/versioned migrations; do not edit an already applied migration in a deployed environment.
