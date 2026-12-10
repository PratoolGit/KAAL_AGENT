# KAAL Technical Architecture & Implementation Specification

**Version:** 0.1 foundation design  
**Status:** implemented foundation / planned product capabilities tracked separately

## 1. Runtime composition

| Unit | Responsibility | Current runtime |
|---|---|---|
| `apps/web` | Workspace control panel | Vite dev server / static build |
| `services/api` | Auth gate, chat, memory, planning, integration metadata, approvals, device control | Fastify Node process |
| `services/api/src/worker.ts` | Durable tool-step execution, Google Workspace tools, and WhatsApp inbound processing/reply | Separate Node worker process |
| `packages/contracts` | Shared task, risk, memory, routing, and plan types | Build-time package |
| `services/api/src/integrations/google` | OAuth state/PKCE, encrypted tokens, Gmail and Calendar fixed API adapters | API process |
| `packages/tool-engine` | Capability grant, environment, approval policy | Backend policy package |
| PostgreSQL | Conversations, tasks, OAuth state/connections, step leases/checkpoints/events, approvals, devices, WhatsApp inbox, usage, audit | Required database |

The API and worker may be deployed independently but must share a database and the same workspace/bootstrap configuration. The API is stateless between requests except for database-owned state.

## 2. Configuration contract

Required API settings:

- `DATABASE_URL`: PostgreSQL connection URI.
- `KAAL_API_TOKEN`: owner bootstrap bearer secret (32+ characters).
- `KAAL_OWNER_ID`, `KAAL_WORKSPACE_ID`, `KAAL_OWNER_EMAIL`: stable first-owner identity.
- `KAAL_PROVIDERS_JSON`: provider descriptor array.
- `KAAL_GOOGLE_CLIENT_ID`, `KAAL_GOOGLE_CLIENT_SECRET`, `KAAL_GOOGLE_REDIRECT_URI`: optional Google Workspace OAuth Web client.
- `KAAL_ENCRYPTION_KEY`: dedicated base64-encoded 32-byte AES key required for Google credential storage.
- `KAAL_WEB_APP_URL`: trusted frontend URL used after the public OAuth callback.

Provider secrets are resolved by `apiKeyEnv` at process startup. Do not accept API keys from public client requests. Provider base URLs should be HTTPS outside local test environments.

WhatsApp settings are optional until the integration is configured. The webhook must be exposed through HTTPS by the deployment edge and use a secret dedicated to the Meta application.

## 3. API authentication and workspace resolution

The initial alpha authenticates a single owner using a server-side bearer token. The token identifies the owner and workspace through server configuration. No route may trust a workspace ID supplied in a request body, URL, or query string. All workspace-owned SQL reads/writes bind the server-resolved IDs.

This bootstrap remains the application login. A separate Google Workspace OAuth connector authorizes Gmail and Calendar actions for the single owner; it does not authenticate users into KAAL. Google OAuth/OIDC application login, session rotation/revocation, workspace membership and roles remain future work.

## 4. Google Workspace OAuth and token protocol

The owner starts POST /api/v1/google/connect from an authenticated session. KAAL generates a random state, stores only its SHA-256 hash plus a ten-minute expiry, and stores a PKCE verifier. The S256 challenge, state, exact redirect URI, requested least-privilege scopes, access_type=offline, and consent are sent to Google's authorization endpoint. The public callback consumes state once, exchanges the authorization code with the PKCE verifier, fetches OpenID Connect userinfo, verifies an email-verified Google account, and persists encrypted tokens. No token is returned to the browser.

Credential encryption uses AES-256-GCM. The AAD includes workspace ID, Google account subject ID, token type (access/refresh), and format version. A dedicated environment-provided key is required; KMS/HSM key rotation is a production hardening requirement. Refresh tokens are encrypted and stored; access tokens refresh server-side as needed. Disconnect attempts Google's revoke endpoint and clears local ciphertext.

The requested scopes are openid, email, profile, gmail.readonly, gmail.compose, calendar.events.owned.readonly, and calendar.events.owned. Gmail compose includes the ability to send; KAAL never exposes this as an unapproved generic tool. Gmail send, Gmail draft creation, and Calendar event creation have separate tool IDs and require exact-action approvals.

## 5. Chat protocol

`POST /api/v1/chat`

Request:

```json
{
  "message": "Help me plan a project",
  "conversationId": "optional-uuid",
  "providerId": "optional-provider-override"
}
```

Response:

```json
{
  "success": true,
  "data": {
    "conversationId": "uuid",
    "message": "...",
    "provider": { "id": "groq", "name": "Groq", "model": "...", "fallbackUsed": false },
    "memoryContextUsed": 2
  }
}
```

The API stores the user message before model invocation. It retrieves a bounded recent history and matching unexpired memories, builds the KAAL identity prompt, invokes the provider router, and persists the assistant reply and usage record. If providers fail, the user message remains saved and the API returns `model_unavailable` without pretending a response was generated.

## 6. Planning protocol

`POST /api/v1/agent/plan`

Request:

```json
{ "objective": "Prepare a comparison of three suitable options" }
```

The router requests a JSON plan containing an optional built-in tool ID and structured tool input per step. Zod validates step count, environment, risk, dependencies, and tool input against the registered tool schema. The backend reclassifies risk using deterministic patterns. Tool IDs are allowlisted; unknown tool IDs are rejected. Manual/unsupported steps are saved as `manual_required`. Executable steps are saved as `pending`; protected writes become `awaiting_approval`. A task is queued automatically when it contains executable steps and no approval is pending.

An approval endpoint requires both approval ID and action hash. It rechecks the stored hash and expiry under a database row lock. Approval is a prerequisite, not a capability grant. The worker independently checks the registered tool, server-side capability grants, and approval decision before executing. Approval expiry blocks the step and pauses the task.

## 7. Execution protocol

The initial built-in tool registry includes `memory.search`, `task.list`, `memory.save`, `gmail.search`, `gmail.create_draft`, `gmail.send`, `calendar.list_events`, and `calendar.create_event`. Every tool declares identifier, description, Zod input schema, required capability, risk level, execution environment, approval requirement, and idempotency. Tool outputs are serialized as JSON and stored on the step; a checkpoint and lifecycle event are committed after completion.

A separate worker claims eligible steps using `FOR UPDATE SKIP LOCKED`, with a per-step lease and bounded attempts. Dependencies must be completed before a step is eligible. The server-side permission engine rechecks the capability grant. Google tools additionally require an active Google OAuth connection and the corresponding granted scope. A tool that requires approval is eligible only when a matching, unexpired approval row is marked approved. Manual steps are never passed to the executor.

The worker supports pause/resume/cancel controls and retry of failed idempotent tools within their attempt budget. On restart, expired leases for idempotent tools can be requeued. Non-idempotent or exhausted steps are failed for manual review to avoid duplicate writes. Expired approvals become blocked and pause the task. This is the foundation engine; arbitrary external connectors, browser, Windows, and plugin execution are still future work.

## 8. Memory protocol

Memory writes require an explicit authenticated request. Records include workspace, owner, category, content, source, importance, and optional expiry. A generated English full-text vector is indexed using GIN. Search ranks full-text matches first, then importance and recency; substring matching provides a fallback. Search never crosses workspace IDs.

Embeddings, automatic extraction, conflict resolution, and document memory are deferred. This version does not silently promote every chat message to long-term memory.

## 9. Device pairing protocol

1. The owner creates a code with an explicit list of capabilities.
2. The API generates an opaque 12-character code, stores only its hash and capability list, and sets a five-minute expiry.
3. The paired client submits the code, device name, and platform to `/device-pairing/complete`.
4. The API locks the pairing row, rejects expired/used codes, creates a device token, stores only its hash, consumes the code, and returns the token once.
5. The device uses its token for `/device/heartbeat`.
6. The owner can revoke the device; subsequent heartbeats fail.

The capability grant list is captured at pairing-code creation and cannot be widened by the companion. Pairing does not yet expose file, browser, or application actions.

## 10. WhatsApp Business protocol

- `GET /webhooks/whatsapp`: validates Meta's subscribe mode, verify token, and returns the challenge.
- `POST /webhooks/whatsapp`: validates `X-Hub-Signature-256` against the exact raw body, extracts inbound text messages, and inserts events using unique `provider_message_id` to make webhook redelivery idempotent.
- Worker: claims one queued event with `FOR UPDATE SKIP LOCKED`, resolves an enabled workspace contact, stores the inbound message, generates a KAAL response, sends via official Graph API, and records the outcome.

Unknown senders become `ignored`. Failure after an ambiguous send does not automatically retry because the provider may already have accepted the outbound message. A production retry/reconciliation strategy must use provider message IDs and delivery-status webhooks.

## 11. API error envelope

```json
{
  "success": false,
  "error": {
    "code": "model_unavailable",
    "message": "KAAL could not reach a configured AI provider."
  }
}
```

Public API error messages are stable and must not include secret material, authorization headers, or raw provider tokens. Internal logs may include sanitized correlation details only.

## 12. Future extension contracts

The next implementation layers should add:

- Google OIDC authentication and service-specific OAuth connections.
- Versioned tool manifests with JSON Schema/Zod input/output validation.
- Durable task queue leasing, checkpoints, idempotency keys, cancellation, and event replay.
- Connector broker with scoped credential handles and audit events.
- Separate Playwright browser worker pool with per-task isolation.
- Signed Windows companion with narrowly scoped local capability handlers.
- Plugin runtime isolation and MCP/skill adapters.
- Voice sessions, streaming, and native clients.
