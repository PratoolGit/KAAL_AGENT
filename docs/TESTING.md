# KAAL Testing Guide

## Local checks

```bash
npm install
npm run typecheck
npm test
npm run build
```

The unit suite covers shared task-state contracts, tool grants and policy decisions, planner risk classification, provider selection/fallback filtering, tool registry schemas, idempotency-aware recovery rules, and WhatsApp signature/event extraction.

## Database checks

Use a dedicated PostgreSQL database for development/test. Apply the migration with `npm run db:migrate`, start the API, and confirm:

- `GET /health/live` returns 200.
- `GET /health/ready` returns 200 only when PostgreSQL responds.
- `GET /api/v1/status` requires a valid KAAL bearer token.
- Memory create/search/delete is workspace-scoped.
- Conversations and messages survive API restarts.
- Task plans, step output/checkpoints, approval decisions, and task events survive API/worker restarts.
- Only registered tool IDs and schema-valid tool inputs are executed.
- `memory.save` cannot run without its exact, unexpired approval.
- Worker recovery requeues idempotent reads but does not replay non-idempotent writes.
- Pause, resume, cancellation, retry limits, dependency blocking, and approval expiry update the task lifecycle accurately.
- A device pairing code is single-use, expires, and cannot be used to expand its original grants.

## WhatsApp test outline

1. Use a Meta developer/test business number and a test recipient that has opted in.
2. Verify the webhook challenge with the configured verify token.
3. Deliver a signed fixture payload and assert that an inbox row is created.
4. Deliver the same provider message ID again and assert that no duplicate row is created.
5. Confirm unregistered senders are ignored by the worker.
6. Confirm registered sender replies use the configured official Graph API credentials.
7. Confirm a failed/ambiguous outbound request is not blindly retried.

Never test outbound messaging using recipients who have not consented.

## Release gates

The current tests are a foundation, not full SRS acceptance. Before alpha, add API integration tests with PostgreSQL, cross-workspace authorization tests, approval bypass tests, webhook replay tests, task recovery tests, and real end-to-end browser tests. Record exact evidence before marking requirements verified.
