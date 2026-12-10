# KAAL Testing Guide

## Local checks

```bash
npm install
npm run typecheck
npm test
npm run build
```

The unit suite covers shared task-state contracts, tool grants and policy decisions, planner risk classification, provider selection/fallback filtering, Gmail/Calendar tool registry schemas, AES-256-GCM token encryption/AAD binding, idempotency-aware recovery rules, and WhatsApp signature/event extraction.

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
- Google OAuth state is single-use and expires; authorization code exchange uses the stored PKCE verifier.
- Stored Google access/refresh tokens are ciphertext and decrypt only with the correct workspace/account/purpose AAD.
- Expired access tokens refresh server-side; revoked/invalid refresh tokens move the connection to reauthorization-required.
- Gmail send/draft and Calendar event creation require a matching, unexpired approval before worker dispatch.
- Disconnect clears local token ciphertext and attempts remote Google token revocation.

## WhatsApp test outline

1. Use a Meta developer/test business number and a test recipient that has opted in.
2. Verify the webhook challenge with the configured verify token.
3. Deliver a signed fixture payload and assert that an inbox row is created.
4. Deliver the same provider message ID again and assert that no duplicate row is created.
5. Confirm unregistered senders are ignored by the worker.
6. Confirm registered sender replies use the configured official Graph API credentials.
7. Confirm a failed/ambiguous outbound request is not blindly retried.

Never test outbound messaging using recipients who have not consented.

## Google Workspace test outline

1. Create a Google Cloud project, enable Gmail API and Google Calendar API, configure the OAuth consent screen, and use a dedicated OAuth Web client.
2. Register the exact KAAL_GOOGLE_REDIRECT_URI; configure server-only client credentials and a dedicated KAAL_ENCRYPTION_KEY.
3. Add the owner as a consent-screen test user when the app is in testing and connect from Integrations.
4. Confirm the callback rejects missing, expired, replayed, and wrong-state values.
5. Confirm the OAuth callback stores only encrypted access/refresh token ciphertext and verifies the returned Google account email.
6. Search a test mailbox, create a test draft after approval, and send only to a controlled consenting test address after approval.
7. List Calendar events, create a test event after approval, and verify event IDs/links in KAAL task output.
8. Disconnect and confirm local ciphertext is cleared and the connection becomes revoked.

A successful CI build does not prove live Google consent, Gmail delivery, or Calendar event behavior. Record live integration results separately and never place access tokens or message bodies in test logs.

## Release gates

The current tests are a foundation, not full SRS acceptance. Before alpha, add API integration tests with PostgreSQL, cross-workspace authorization tests, approval bypass tests, webhook replay tests, task recovery tests, and real end-to-end browser tests. Record exact evidence before marking requirements verified.
