# KAAL Security Model — Alpha Foundation

## Principles

1. Least privilege by default.
2. Server-side authorization is authoritative; model reasoning is never an authorization mechanism.
3. Workspace-owned resources are queried with server-resolved workspace identifiers.
4. Secrets are not returned to browser clients, prompts, normal logs, or audit metadata.
5. Local execution and cloud execution are separate trust domains.
6. High-impact actions require a specific, unexpired approval bound to the exact proposal.
7. External side effects are not automatically retried after ambiguous outcomes.

## Current authentication boundary

The initial alpha uses a single-owner bearer token (`KAAL_API_TOKEN`) as a development bootstrap. The secret must be at least 32 characters. It is compared in constant time. The browser keeps it in `sessionStorage` for the current tab session. This is not a replacement for the SRS Google OAuth/OIDC identity and session system.

Do not expose the API publicly without TLS, rate-limit tuning, secure session authentication, origin restriction, and operational monitoring. Do not reuse an AI provider API key as the KAAL API token.

## Provider secrets

Provider descriptors refer to environment variable names. The API reads the actual API key server-side. Public provider status includes only whether a provider is configured. Never put provider keys in `VITE_*` variables or commit `.env` files.

## Memory and prompt injection

Memory is workspace-scoped and user-managed. Secrets and credentials must not be saved as semantic memories. Retrieved memories are context, not higher-priority instructions. Messages, email bodies, browser content, documents, and provider output are untrusted content and cannot override the KAAL identity or system policy.

## Tool policy and approvals

The tool-engine package checks capability grants and execution environment. Read-only mode rejects write/action capabilities. The initial Windows local policy denies remote shell capabilities. High-risk actions require explicit approval, even under high-autonomy policy. The approval hash is computed from the exact proposal and must match at decision time.

The planner's risk labels are not trusted alone: deterministic backend rules independently classify potentially destructive, financial, external-communication, publishing, account, and system actions as high risk.

## Device pairing

Pairing codes expire after five minutes and are stored as SHA-256 hashes. Capabilities are stored with the code at owner authorization time; the companion cannot widen them when completing pairing. Device bearer tokens are returned once and stored only as hashes. Revocation invalidates heartbeats.

## WhatsApp Business

Only official Meta Cloud API routes are supported. The inbound webhook must pass raw-body HMAC-SHA256 verification. Provider message IDs are unique to prevent duplicate inbox entries. The owner must register allowed sender IDs. Unknown senders are ignored. Review WhatsApp Business policy, opt-in, messaging windows, and template rules before any production launch.

## Logging and audit

Fastify redacts authorization and cookie headers. Audit rows capture metadata and action identifiers, not raw chat text, provider tokens, or WhatsApp secrets. Audit table immutability, retention, managed key storage, encryption at rest, and administrator controls require additional production hardening.

## Current limitations / required hardening

- Replace the single-owner bootstrap token with Google OAuth/OIDC, secure sessions, and multi-user memberships.
- Add managed KMS-backed credential encryption and per-integration OAuth token lifecycle.
- Add explicit CSRF protections for cookie-based sessions when introduced.
- Add security headers/CSP for production deployment and a reviewed CORS policy.
- Add webhook rate limits and replay/event freshness controls.
- Add idempotency and reconciliation for each side-effecting connector action.
- Add isolated browser workers and a signed, sandboxed local companion runtime.
- Add dependency scanning, secret scanning, penetration testing, and tenant-isolation tests before beta.
