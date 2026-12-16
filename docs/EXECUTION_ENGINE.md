# KAAL Agent Execution Engine

## Scope

This milestone moves KAAL beyond plan-only behavior by introducing a durable, permission-checked executor for a deliberately small set of built-in tools. It does not enable arbitrary shell commands, arbitrary HTTP requests, third-party connector actions, browser automation, or Windows computer control.

## Registered tools

| Tool | Capability | Risk | Approval | Idempotent |
|---|---|---|---|---|
| `memory.search` | `memory.search` | Low | No | Yes |
| `task.list` | `task.read` | Low | No | Yes |
| `memory.save` | `memory.create` | Medium | Always | No |

Each registry entry has a Zod input schema and an implementation in the trusted API process. The model can propose a tool identifier and input, but cannot create new registry entries or grant capabilities. Planner validation rejects unknown IDs and invalid structured inputs.

## Execution lifecycle

1. The planner asks the configured model for a structured plan.
2. The backend validates dependencies, tool IDs, and tool inputs; applies deterministic risk classification; and persists task/step records.
3. Tasks with executable steps and no pending approvals enter `queued`. Manual-only steps remain `manual_required`.
4. The separate worker claims an eligible step with `FOR UPDATE SKIP LOCKED` and an expiring lease.
5. The executor rechecks the registered capability and exact approval state.
6. A tool result, checkpoint, step status, and event record are written to PostgreSQL.
7. The task is recalculated as queued, awaiting approval, paused, failed, cancelled, or completed.
8. When every step is complete, the worker stores a deterministic `tasks.result` report listing successful tool responses and adds a completion event to the timeline. The task detail UI shows this evidence alongside an explicit note that external state changes were not independently verified.

Dependencies are resolved by step order; a step runs only after all declared prerequisite steps are completed. Dependencies that cannot be met automatically become blocked rather than left in an infinite queued state.

## Recovery and retry

The worker recovers expired leases on startup. Idempotent tools can be requeued while they remain within their attempt budget. Non-idempotent tools such as `memory.save` are never automatically replayed after an ambiguous interruption. Such steps are marked failed with an ambiguity reason for manual review.

A task owner can pause, resume, cancel, or request a retry. The retry endpoint rejects tasks whose failed step is non-idempotent or has exhausted its attempt budget. A cancellation request is checked between steps; it does not claim to forcibly interrupt an already-running external side effect.

Pending approvals expire. Expiry marks the approval expired, blocks the affected step, and pauses the task. Approval decisions are bound to the hash of the exact proposed action and tool input.

## API controls

- `POST /api/v1/tasks/:id/run`
- `POST /api/v1/tasks/:id/pause`
- `POST /api/v1/tasks/:id/resume`
- `POST /api/v1/tasks/:id/cancel`
- `POST /api/v1/tasks/:id/retry`
- `GET /api/v1/tasks/:id/events`

The worker runs with `npm run dev:worker` during local development and must share the API's PostgreSQL database and workspace bootstrap configuration.

## Explicit limitations

- There is no general-purpose code interpreter, unrestricted shell, or arbitrary tool execution.
- Cloud browser and Windows local steps remain manual until isolated runtimes are implemented.
- Gmail, Calendar, Drive, WhatsApp outbound actions from agent plans, and other third-party connectors are not part of the generic tool registry.
- A completed task records successful registered tool responses, not independent proof of external state changes. Tool-specific outcome verifiers remain future work.
- The initial workspace capability grant list is a server-side alpha default. A full user-facing policy editor is not yet implemented.
