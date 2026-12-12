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

## Google Workspace OAuth and stored credentials

The Google Workspace integration is distinct from KAAL application login. The KAAL control panel still uses the single-owner KAAL_API_TOKEN bootstrap. Google OAuth is used only to connect the owner's Gmail and Calendar account.

The authorization flow uses a random one-time state value stored as a SHA-256 hash, a ten-minute expiry, PKCE S256, exact redirect URI matching, offline access, and OpenID Connect email verification. The browser receives only the Google authorization URL and a final success/failure redirect; access/refresh tokens are never returned to the frontend. State is consumed once before exchanging the code.

Google access and refresh tokens are encrypted with AES-256-GCM before PostgreSQL storage. AAD binds each token to the workspace, provider account ID, and token purpose, so ciphertext cannot be moved between accounts or token fields. KAAL_ENCRYPTION_KEY must be a dedicated 32-byte base64 key held only by the API service. It is environment-managed in this alpha, not KMS-managed; production must use managed key storage/rotation and backup procedures. Disconnect attempts Google's token-revocation endpoint and clears local ciphertext even if remote revocation is unavailable.

Requested scopes are Gmail read/compose and Calendar events read/create on calendars the user owns. Gmail compose can send mail, so Gmail sending is exposed only as a high-risk approval-gated tool. Draft creation and Calendar event creation are also approval-gated. Google API credentials are never added to model prompts, memory, audit metadata, or browser state.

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

- Replace the single-owner bootstrap token with Google OAuth/OIDC application login, secure sessions, and multi-user memberships. The current Google Workspace OAuth flow is a connector, not app login.
- Replace the alpha environment-managed Google token encryption key with KMS/HSM-backed credential encryption, managed rotation, and per-integration secret lifecycle.
- Add explicit CSRF protections for cookie-based sessions when introduced.
- Add security headers/CSP for production deployment and a reviewed CORS policy.
- Add webhook rate limits and replay/event freshness controls.
- Add provider idempotency/reconciliation for Gmail send, drafts, and Calendar writes; ambiguous external outcomes remain manual-review-only.
- Add isolated browser workers and a signed, sandboxed local companion runtime.
- Add dependency scanning, secret scanning, penetration testing, and tenant-isolation tests before beta.


## Cloud database credential vault

Remote database URIs are accepted only over the authenticated, workspace-scoped Connections API. The server tests each new connection before persisting it, encrypts the complete URI with AES-256-GCM and per-connection associated data, and never returns or logs the original URI in normal API responses. List endpoints expose safe metadata only. API route logs redact authorization headers; provider error details returned to clients are normalized.

PostgreSQL-compatible connections require TLS and public-hostname resolution; MongoDB inputs are restricted to Atlas SRV hostnames. Deployment egress controls and managed-provider network allowlists remain required defenses. This alpha does not provide arbitrary SQL/MongoDB queries, schema enumeration, or database write tools to models. Those capabilities require a separate explicit dataset and capability grant design.


## Owner-granted database datasets

Database connections are not automatically agent permissions. The owner must choose an inspected table/view or MongoDB collection and create a read-only grant. A grant is scoped to a specific connection, workspace, and user. The planner sees database read tools only while at least one grant is active. The tools accept only an opaque grant ID and a bounded row count; no free-form SQL, MongoDB query documents, file-system paths, or command text are accepted. The API and worker re-check the grant at execution time, so a revoked grant or disconnected database blocks queued work.

The external database credential may technically possess wider rights than KAAL uses. The preview adapters issue only bounded read operations; configure a database account with least-privilege SELECT/list/find permissions at the provider as an additional defense. No write connector is enabled in this milestone.

## Native Windows app secrets and process boundary

The desktop shell creates the local KAAL API token and integration encryption key using the OS cryptographic random source. These secrets and provider API keys are stored in a per-user app-data configuration file rather than in the installed program directory or web frontend. Windows user profile ACLs protect that file; the application never returns provider keys to the web UI. The bundled Node service listens on loopback, and the database listener is also loopback-only. The Tauri shell manages and terminates the local child process tree when it exits. The current alpha does not yet use Windows Credential Manager/DPAPI for key encryption or run its service as a separate Windows background service.
