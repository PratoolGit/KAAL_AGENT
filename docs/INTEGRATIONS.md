# KAAL Integrations — Initial Scope

## AI providers

The model router accepts providers that expose an OpenAI Chat Completions-compatible endpoint. Provider IDs, model names, priorities, and capabilities are configured through `KAAL_PROVIDERS_JSON`. API keys are read from the named environment variables. Current sample targets are Gemini, Groq, and NVIDIA NIM; availability and capabilities depend on each provider account and selected model.

## WhatsApp Business

The initial WhatsApp implementation uses the official Meta WhatsApp Business Platform Cloud API. It supports webhook verification, raw-body signature checking, inbound text message deduplication, contact allowlisting, queue persistence, and text replies from a worker. It does not implement templates, delivery/read receipt handling, media, business onboarding, or production compliance review.

Do not connect WhatsApp Web or automate the consumer web client. Before production, validate opt-in, business verification, approved template usage, messaging windows, recipient restrictions, quality limits, and all current Meta policy requirements.

## Computer access

The foundation includes a device pairing protocol and a policy model for `cloud_browser` and `windows_local` execution environments. Actual isolated browser navigation and Windows file/application actions are not present yet. Device grants are explicit and revocable. The API does not offer a remote shell.

## Planned integration contract

Every connector should declare identity/version, auth method, capability metadata, input/output schemas, permission requirements, risk level, execution environment, timeout/retry/idempotency behavior, health test, error mapping, credential reference, disconnect/revocation, and audit semantics.


### WhatsApp worker recovery

The initial deployment uses one configured owner workspace and one Meta phone-number configuration. Inbound messages are matched only against contacts in that workspace. A worker item left in `processing` for more than three minutes after a restart is marked failed for manual review; it is not automatically resent because the provider may already have accepted an outbound reply before the interruption.
