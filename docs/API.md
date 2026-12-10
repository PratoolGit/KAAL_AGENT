# KAAL API Reference — Alpha

## Transport and authentication

Base URL is the API origin. Versioned routes use `/api/v1`. All `/api/v1/*` routes require `Authorization: Bearer <KAAL_API_TOKEN>`. The webhook and device bootstrap routes have their own verification mechanisms. JSON is used unless a route returns the plain-text Meta verification challenge.

## Response envelopes

Success:

```json
{ "success": true, "data": {} }
```

Failure:

```json
{ "success": false, "error": { "code": "invalid_request", "message": "..." } }
```

## Endpoints

| Method | Path | Input / output |
|---|---|---|
| GET | `/health/live` | Process liveness |
| GET | `/health/ready` | PostgreSQL readiness |
| GET | `/api/v1/status` | KAAL version, providers, capability availability |
| POST | `/api/v1/chat` | `{ message, conversationId?, providerId? }` |
| GET | `/api/v1/conversations` | Recent workspace conversations |
| GET | `/api/v1/conversations/:id/messages` | Persisted conversation messages |
| POST | `/api/v1/agent/plan` | `{ objective, providerId? }` |
| GET | `/api/v1/tasks` | Recent tasks |
| GET | `/api/v1/tasks/:id` | Task, steps, outputs, approval summaries |
| POST | `/api/v1/tasks/:id/run` | Queue an eligible paused task |
| POST | `/api/v1/tasks/:id/pause` | Pause a queued/running task |
| POST | `/api/v1/tasks/:id/resume` | Resume after checking pending approvals |
| POST | `/api/v1/tasks/:id/cancel` | Request cancellation |
| POST | `/api/v1/tasks/:id/retry` | Retry only failed idempotent tools within their attempt budget |
| GET | `/api/v1/tasks/:id/events` | Ordered task execution event history |
| GET | `/api/v1/approvals` | Pending unexpired approvals |
| POST | `/api/v1/approvals/:id/decision` | `{ decision: "approved"\|"rejected", actionHash }` |
| GET | `/api/v1/memory` | Memory list; optional `?q=` search |
| POST | `/api/v1/memory` | `{ category, content, importance?, expiresAt? }` |
| DELETE | `/api/v1/memory/:id` | Delete memory within the workspace |
| GET | `/api/v1/integrations` | Configured integration/provider status |
| GET | `/api/v1/google/status` | Connected Google identity and granted scopes |
| POST | `/api/v1/google/connect` | Create OAuth authorization URL (PKCE + one-time state) |
| DELETE | `/api/v1/google/connection` | Revoke/clear stored Google credentials |
| GET | `/oauth/google/callback` | Google OAuth callback; consumes one-time state and redirects without exposing tokens |
| GET | `/api/v1/google/status` | Connected Google identity, state, scopes |
| POST | `/api/v1/google/connect` | Create OAuth authorization URL (PKCE + one-time state) |
| DELETE | `/api/v1/google/connection` | Revoke provider token and clear local credentials |
| GET | `/api/v1/integrations/whatsapp/contacts` | Registered sender IDs |
| POST | `/api/v1/integrations/whatsapp/contacts` | `{ waId, label? }` |
| DELETE | `/api/v1/integrations/whatsapp/contacts/:id` | Disable sender mapping |
| GET | `/api/v1/devices` | Paired device status and grants |
| POST | `/api/v1/devices/pairing` | `{ capabilities: string[] }` |
| DELETE | `/api/v1/devices/:id` | Revoke device token |
| GET | `/webhooks/whatsapp` | Meta webhook verification query |
| POST | `/webhooks/whatsapp` | Signed Meta webhook payload |
| POST | `/device-pairing/complete` | `{ code, name, platform }` |
| POST | `/device/heartbeat` | Device bearer token |

## Status semantics

`/api/v1/status` deliberately distinguishes implemented features from planned or unavailable capabilities. For example, `windowsCompanion: "pairing_protocol"` means pairing and revocation are present; it does not mean local file operations or arbitrary desktop control are available.

## Google OAuth callback

`GET /oauth/google/callback` is a public redirect endpoint because Google calls it after consent. It accepts only a one-time state value created by the authenticated `/api/v1/google/connect` route, checks its ten-minute expiry and single-use flag, and exchanges the authorization code with the stored PKCE verifier. The callback redirects to the configured `KAAL_WEB_APP_URL`; it does not return tokens to the browser. The callback route intentionally returns only a generic success/failure result.

Google OAuth is a service connection for the single-owner workspace. It does not replace `KAAL_API_TOKEN` login. OAuth client credentials and a dedicated 32-byte `KAAL_ENCRYPTION_KEY` must exist on the API server. Access and refresh tokens are encrypted with AES-256-GCM and workspace/account/token-purpose associated data before PostgreSQL storage.

## Execution semantics

The API exposes only tools registered by the server. Planner output contains an exact tool ID and structured input; unknown tools or schema-invalid input are rejected. Worker execution rechecks capability policy and exact approval status. The current built-ins are `memory.search`, `task.list`, approval-gated `memory.save`, `gmail.search`, approval-gated `gmail.create_draft` and `gmail.send`, `calendar.list_events`, and approval-gated `calendar.create_event`. Google read actions require a connected account and the relevant granted OAuth scope. Gmail draft/send and Calendar event creation require an exact, unexpired approval; the worker checks that approval again before dispatch. Unsupported local/cloud-browser steps are recorded as manual steps and are not dispatched.

Tasks are queued automatically when they contain executable steps and have no pending approvals. A task with approvals waits until every required approval is resolved. Approval expiry blocks that step. The worker persists leases, checkpoints, outputs, and events. Automatic recovery/retry is limited to idempotent tools; non-idempotent ambiguous outcomes require manual review.

## Approval semantics

Approval is a record of consent to the exact action proposal. It is not execution. A changed proposal hash, expired request, or previously decided request is rejected. An approved registered action is queued only after the final pending approval is resolved; execution success is reported separately in the task event/output history.
