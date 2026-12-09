# KAAL Technical Architecture & Implementation Specification

**Version:** 0.1 foundation design  
**Status:** implemented foundation / planned product capabilities tracked separately

## 1. Runtime composition

| Unit | Responsibility | Current runtime |
|---|---|---|
| `apps/web` | Workspace control panel | Vite dev server / static build |
| `services/api` | Auth gate, chat, memory, planning, integration metadata, approvals, device control | Fastify Node process |
| `services/api/src/worker.ts` | Durable WhatsApp inbound processing and official reply send | Separate Node worker process |
| `packages/contracts` | Shared task, risk, memory, routing, and plan types | Build-time package |
| `packages/tool-engine` | Capability grant, environment, approval policy | Backend policy package |
| PostgreSQL | Conversations, tasks, approvals, devices, WhatsApp inbox, usage, audit | Required database |

The API and worker may be deployed independently but must share a database and the same workspace/bootstrap configuration. The API is stateless between requests except for database-owned state.

## 2. Configuration contract

Required API settings:

- `DATABASE_URL`: PostgreSQL connection URI.
- `KAAL_API_TOKEN`: owner bootstrap bearer secret (32+ characters).
- `KAAL_OWNER_ID`, `KAAL_WORKSPACE_ID`, `KAAL_OWNER_EMAIL`: stable first-owner identity.
- `KAAL_PROVIDERS_JSON`: provider descriptor array.

Provider secrets are resolved by `apiKeyEnv` at process startup. Do not accept API keys from public client requests. Provider base URLs should be HTTPS outside local test environments.

WhatsApp settings are optional until the integration is configured. The webhook must be exposed through HTTPS by the deployment edge and use a secret dedicated to the Meta application.

## 3. API authentication and workspace resolution

The initial alpha authenticates a single owner using a server-side bearer token. The token identifies the owner and workspace through server configuration. No route may trust a workspace ID supplied in a request body, URL, or query string. All workspace-owned SQL reads/writes bind the server-resolved IDs.

This bootstrap is intentionally replaceable. M2 adds Google OAuth/OIDC, session rotation/revocation, workspace membership and roles, and account lifecycle APIs.

## 4. Chat protocol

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

## 5. Planning protocol

`POST /api/v1/agent/plan`

Request:

```json
{ "objective": "Prepare a comparison of three suitable options" }
```

The router requests a JSON plan. Zod validates the response, step count, environment, risk shape, and dependencies. The backend reclassifies risk using deterministic patterns. High-risk steps become `awaiting_approval` and receive a SHA-256 hash over the exact proposal fields. Other steps are saved as `pending`; the task is marked `paused` with an explicit reason because the action execution runtime is not yet enabled.

An approval endpoint requires both the approval ID and action hash. It rechecks the stored hash and expiry under a database row lock. The approval endpoint records a decision only; it must not dispatch an external action until the future execution engine is wired to an independently validated capability.

## 6. Memory protocol

Memory writes require an explicit authenticated request. Records include workspace, owner, category, content, source, importance, and optional expiry. A generated English full-text vector is indexed using GIN. Search ranks full-text matches first, then importance and recency; substring matching provides a fallback. Search never crosses workspace IDs.

Embeddings, automatic extraction, conflict resolution, and document memory are deferred. This version does not silently promote every chat message to long-term memory.

## 7. Device pairing protocol

1. The owner creates a code with an explicit list of capabilities.
2. The API generates an opaque 12-character code, stores only its hash and capability list, and sets a five-minute expiry.
3. The paired client submits the code, device name, and platform to `/device-pairing/complete`.
4. The API locks the pairing row, rejects expired/used codes, creates a device token, stores only its hash, consumes the code, and returns the token once.
5. The device uses its token for `/device/heartbeat`.
6. The owner can revoke the device; subsequent heartbeats fail.

The capability grant list is captured at pairing-code creation and cannot be widened by the companion. Pairing does not yet expose file, browser, or application actions.

## 8. WhatsApp Business protocol

- `GET /webhooks/whatsapp`: validates Meta's subscribe mode, verify token, and returns the challenge.
- `POST /webhooks/whatsapp`: validates `X-Hub-Signature-256` against the exact raw body, extracts inbound text messages, and inserts events using unique `provider_message_id` to make webhook redelivery idempotent.
- Worker: claims one queued event with `FOR UPDATE SKIP LOCKED`, resolves an enabled workspace contact, stores the inbound message, generates a KAAL response, sends via official Graph API, and records the outcome.

Unknown senders become `ignored`. Failure after an ambiguous send does not automatically retry because the provider may already have accepted the outbound message. A production retry/reconciliation strategy must use provider message IDs and delivery-status webhooks.

## 9. API error envelope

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

## 10. Future extension contracts

The next implementation layers should add:

- Google OIDC authentication and service-specific OAuth connections.
- Versioned tool manifests with JSON Schema/Zod input/output validation.
- Durable task queue leasing, checkpoints, idempotency keys, cancellation, and event replay.
- Connector broker with scoped credential handles and audit events.
- Separate Playwright browser worker pool with per-task isolation.
- Signed Windows companion with narrowly scoped local capability handlers.
- Plugin runtime isolation and MCP/skill adapters.
- Voice sessions, streaming, and native clients.
