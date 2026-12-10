# KAAL Integrations — Initial Scope

## AI providers

The model router accepts providers that expose an OpenAI Chat Completions-compatible endpoint. Provider IDs, model names, priorities, and capabilities are configured through `KAAL_PROVIDERS_JSON`. API keys are read from the named environment variables. Current sample targets are Gemini, Groq, and NVIDIA NIM; availability and capabilities depend on each provider account and selected model.

## Google Workspace — Gmail and Calendar

Google Workspace is connected from the Integrations page using a server-side Google OAuth 2.0 web application flow. Configure a Google OAuth client, enable Gmail API and Google Calendar API, and register the exact KAAL_GOOGLE_REDIRECT_URI value. The OAuth connection requests offline access and uses a one-time state plus PKCE S256 verifier. It is not KAAL application sign-in.

Required server configuration:
- KAAL_GOOGLE_CLIENT_ID and KAAL_GOOGLE_CLIENT_SECRET from a Google OAuth Web application client.
- KAAL_GOOGLE_REDIRECT_URI registered exactly in Google Cloud Console.
- KAAL_ENCRYPTION_KEY as a separate base64-encoded 32-byte key (openssl rand -base64 32).
- KAAL_WEB_APP_URL as the trusted frontend URL used after the public OAuth callback.

Granted scopes are OpenID email/profile identity, Gmail read-only plus compose, and Calendar events read/write on calendars owned by the account. Gmail compose includes send capability, but KAAL keeps gmail.send as a distinct high-risk tool. The registry provides:
- gmail.search — read-only message query, headers and snippets.
- gmail.create_draft — creates a Gmail draft after exact owner approval.
- gmail.send — sends an email only after exact owner approval.
- calendar.list_events — read-only event listing.
- calendar.create_event — creates a timed primary-calendar event only after exact owner approval; no guests are added.

Tokens are encrypted with AES-256-GCM and account/workspace-bound associated data. The API refreshes access tokens server-side and never returns credentials to the web app. Gmail read and compose scopes are restricted scopes; before external production release, complete Google's OAuth consent-screen configuration and any required app verification/security assessment. Testing projects should add only intended test users.

## WhatsApp Business

The initial WhatsApp implementation uses the official Meta WhatsApp Business Platform Cloud API. It supports webhook verification, raw-body signature checking, inbound text message deduplication, contact allowlisting, queue persistence, and text replies from a worker. It does not implement templates, delivery/read receipt handling, media, business onboarding, or production compliance review.

Do not connect WhatsApp Web or automate the consumer web client. Before production, validate opt-in, business verification, approved template usage, messaging windows, recipient restrictions, quality limits, and all current Meta policy requirements.

## Computer access

The foundation includes a device pairing protocol and a policy model for `cloud_browser` and `windows_local` execution environments. Actual isolated browser navigation and Windows file/application actions are not present yet. Device grants are explicit and revocable. The API does not offer a remote shell.

## Planned integration contract

Every connector should declare identity/version, auth method, capability metadata, input/output schemas, permission requirements, risk level, execution environment, timeout/retry/idempotency behavior, health test, error mapping, credential reference, disconnect/revocation, and audit semantics.


### WhatsApp worker recovery

The initial deployment uses one configured owner workspace and one Meta phone-number configuration. Inbound messages are matched only against contacts in that workspace. A worker item left in `processing` for more than three minutes after a restart is marked failed for manual review; it is not automatically resent because the provider may already have accepted an outbound reply before the interruption.
