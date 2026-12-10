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

## Execution semantics

The API exposes only tools registered by the server. Planner output contains an exact tool ID and structured input; unknown tools or schema-invalid input are rejected. Worker execution rechecks capability policy and exact approval status. The current built-ins are `memory.search`, `task.list`, and approval-gated `memory.save`. Unsupported local/cloud-browser steps are recorded as manual steps and are not dispatched.

Tasks are queued automatically when they contain executable steps and have no pending approvals. A task with approvals waits until every required approval is resolved. Approval expiry blocks that step. The worker persists leases, checkpoints, outputs, and events. Automatic recovery/retry is limited to idempotent tools; non-idempotent ambiguous outcomes require manual review.

## Approval semantics

Approval is a record of consent to the exact action proposal. It is not execution. A changed proposal hash, expired request, or previously decided request is rejected. The current alpha returns `executionStarted: false` for every decision.
