# KAAL — Personal Intelligence

KAAL is a persistent personal AI assistant designed to understand objectives, plan multi-step work, remember useful context, route requests across model providers, and act through explicitly authorized cloud integrations and paired local devices.

<aside>
  **KAAL Alpha · Foundation + Advanced Agent Intelligence** — the repository includes authenticated chat, automatic model routing, PostgreSQL-backed long-term memory, structured plans, an allowlisted built-in tool registry, a durable task worker with checkpoints and recovery, exact-action approvals, official WhatsApp Business webhook intake, and a React control panel. It is not yet the complete KAAL product described in the SRS.
</aside>

## Product principles

- **One identity:** KAAL should feel like the same personal assistant across conversations and devices.
- **Hybrid by design:** cloud tasks can run independently; local-only actions require a paired device and a specific capability grant.
- **Automatic intelligence:** the model router selects among configured compatible providers and safely falls back for read-only generation failures.
- **Long-term memory:** user-controlled, searchable, workspace-scoped, and removable.
- **Permission-bounded autonomy:** model output never grants itself access. High-impact actions require approval tied to an exact action hash.
- **Truthful execution:** a plan is not an execution, and an accepted API request is not proof of final completion.
- **Official integrations:** WhatsApp support uses the official Meta WhatsApp Business Platform only.

## Current capabilities

| Capability | Current state |
|---|---|
| KAAL identity and chat | Implemented; API-token bootstrap authentication |
| Automatic model routing | Implemented for configured OpenAI Chat Completions-compatible endpoints |
| Gemini, Groq, NVIDIA NIM targets | Configuration examples included; requires valid provider keys and model access |
| Provider fallback | Implemented for failed model-generation requests; no external action retry |
| Long-term memory | PostgreSQL create, search, list, and delete; injected into chat context |
| Task planning | Objective-aware memory retrieval, independent plan review, validated tool inputs, dependencies, risk labels, and approvals |
| Agent execution engine | Durable database worker, leases, checkpoints, task events, pause/resume/cancel, safe retries |
| Built-in tools | Memory/task tools plus Gmail search/draft/send and Calendar event read/create |
| Google Workspace | OAuth 2.0 + PKCE, encrypted refresh tokens, Gmail and Calendar connector actions |
| Approval foundation | Pending approval records; approval bound to the exact proposed action hash |
| WhatsApp Business | Meta webhook verification, HMAC validation, idempotent inbox, background reply worker |
| Windows companion pairing | One-time pairing code, device token hashing, scoped capability grants, heartbeat, revoke |
| Cloud browser execution | Planned; not enabled in this foundation build |
| Windows local execution | Pairing protocol and policy groundwork only; action runtime is planned |
| Google OAuth for Workspace | Implemented for Gmail/Calendar connection; API-token remains the KAAL app login bootstrap |
| Android client | Planned |
| Voice | Planned |
| Plugins / MCP / skills runtime | Planned |

## Technology

- Node.js 22.12+
- TypeScript
- Fastify 5
- PGlite for the local profile; PostgreSQL for hosted/multi-user deployments
- React + Vite
- Shared contracts and a backend permission policy package

Docker, Redis, and Ollama are not mandatory dependencies.

## Quick start

KAAL includes a guided first-run setup and an all-in-one local profile. You do not need to install PostgreSQL just to run the personal/local version.

### 1. Install dependencies

```bash
npm install
```

### 2. Run the setup wizard

```bash
npm run setup
```

The wizard generates a strong KAAL API token and encryption key, then helps configure one or more OpenAI-compatible model providers. Groq is the recommended quick start; Gemini, NVIDIA NIM, and custom compatible endpoints are also supported. API keys are stored only in the server-side `services/api/.env` file, which is ignored by Git. The API token is shown at the end so you can connect the web UI.

You can skip provider setup and run the wizard again later, but AI chat and planning need at least one working provider API key.

### 3. Start the complete local application

```bash
npm run dev:local
```

This single command starts a persistent embedded PostgreSQL-compatible database, applies migrations, and launches the API, task worker, and web UI. Open [http://localhost:5173](http://localhost:5173), paste the API token from the setup wizard, and start using KAAL.

Local data is stored under `data/kaal`. The embedded database is bound to `127.0.0.1`; do not expose its database port to your network.

### Production and multi-user deployments

The embedded database is intended for the single-user local profile. For a hosted or multi-user deployment, keep using a regular PostgreSQL server: set `DATABASE_URL` in `services/api/.env`, run `npm run db:migrate`, then start the API, web app, and worker using the standard commands below. PGlite Socket documents that its connection multiplexer does not guarantee every normal multi-client PostgreSQL use case; the local mode does not replace production PostgreSQL.

Google Workspace and WhatsApp Business remain optional official integrations. Their OAuth, business-account, consent, and provider credentials cannot be eliminated by a local setup wizard; configure them when you enable those services. See [Quick start and deployment profiles](docs/QUICKSTART.md) for complete setup and migration notes.

### Standard service commands

For an existing external PostgreSQL database, open separate terminals from the repository root:

```bash
npm run db:migrate
npm run dev
npm run dev:web
npm run dev:worker
```

The API creates the single-owner bootstrap workspace on startup. `KAAL_API_TOKEN` continues to authenticate the KAAL control panel; Google Workspace OAuth connects Gmail/Calendar data and does not replace KAAL login or add multi-user accounts.

## AI provider configuration

`KAAL_PROVIDERS_JSON` is an array of provider descriptors. The descriptor names an environment variable containing the API key; the secret itself is read only by the backend.

```json
[
  {
    "id": "groq",
    "name": "Groq",
    "baseUrl": "https://api.groq.com/openai/v1",
    "apiKeyEnv": "GROQ_API_KEY",
    "model": "openai/gpt-oss-120b",
    "priority": 10,
    "capabilities": ["text", "json"]
  }
]
```

KAAL uses the OpenAI Chat Completions-compatible interface. Not every provider/model supports every capability. Configure model names that are enabled for your own account. In `auto` mode, configured providers are ordered by priority and capability fit. A provider override can be selected for a single chat/plan request. Provider credentials are not returned by `/api/v1/status`.

## Google Workspace setup

Enable the Gmail API and Google Calendar API in a Google Cloud project. Create an OAuth client of type **Web application** and register the exact value of `KAAL_GOOGLE_REDIRECT_URI` as an authorized redirect URI (local default: `http://localhost:3001/oauth/google/callback`). Configure the OAuth consent screen and add test users while the app is in testing. Set `KAAL_GOOGLE_CLIENT_ID`, `KAAL_GOOGLE_CLIENT_SECRET`, `KAAL_GOOGLE_REDIRECT_URI`, `KAAL_WEB_APP_URL`, and a separate `KAAL_ENCRYPTION_KEY` generated with `openssl rand -base64 32`. Keep the encryption key and OAuth client secret on the API server only.

Connect the account from **Integrations → Google Workspace**. KAAL requests Gmail message read and compose permissions plus read/create access to events on calendars you own. Gmail search and Calendar event listing are read-only. Creating a Gmail draft, sending an email, and creating a Calendar event each require a separate exact-action approval in KAAL. The approval is then queued for the background worker; final results appear in task history. Google OAuth scopes and production verification requirements are documented in [Google Workspace setup](docs/GOOGLE_WORKSPACE.md).

## WhatsApp Business setup

Use Meta's official WhatsApp Business Platform / Cloud API. Configure `KAAL_WHATSAPP_VERIFY_TOKEN`, `KAAL_WHATSAPP_APP_SECRET`, `KAAL_WHATSAPP_ACCESS_TOKEN`, and `KAAL_WHATSAPP_PHONE_NUMBER_ID`. Expose `/webhooks/whatsapp` over HTTPS and set it as the Meta webhook callback for the `messages` field.

Register allowed sender IDs from the Integrations page. The webhook verifies `X-Hub-Signature-256` against the original request bytes, stores inbound text events idempotently, and returns promptly. The worker processes queued events and replies through the official Graph API. Unknown senders are ignored. Review Meta's business onboarding, opt-in, messaging-window, and template requirements before production use.

## API surface (initial)

All `/api/v1/*` routes require `Authorization: Bearer <KAAL_API_TOKEN>`.

| Method | Route | Purpose |
|---|---|---|
| GET | `/health/live` | Liveness |
| GET | `/health/ready` | Database readiness |
| GET | `/api/v1/status` | KAAL identity, providers, capabilities |
| POST | `/api/v1/chat` | Persistent chat completion |
| GET | `/api/v1/conversations` | List conversations |
| GET | `/api/v1/conversations/:id/messages` | Conversation history |
| POST | `/api/v1/agent/plan` | Create and persist a task plan |
| GET | `/api/v1/tasks` | List tasks |
| GET | `/api/v1/tasks/:id` | Task, steps, approvals |
| GET | `/api/v1/approvals` | Pending approvals |
| POST | `/api/v1/approvals/:id/decision` | Approve/reject the exact proposed action |
| GET/POST | `/api/v1/memory` | List/search or create memories |
| DELETE | `/api/v1/memory/:id` | Delete a memory |
| GET | `/api/v1/integrations` | Integration/provider status |
| GET | `/api/v1/google/status` | Connected Google account and granted scopes |
| POST | `/api/v1/google/connect` | Generate one-time OAuth authorization URL |
| DELETE | `/api/v1/google/connection` | Revoke/clear stored Google credentials |
| GET/POST | `/api/v1/integrations/whatsapp/contacts` | Manage allowed WhatsApp senders |
| GET/POST | `/api/v1/devices` | List devices / create pairing code |
| DELETE | `/api/v1/devices/:id` | Revoke a paired device |
| POST | `/device-pairing/complete` | Complete one-time pairing from a companion |
| POST | `/device/heartbeat` | Device-token heartbeat |
| GET/POST | `/webhooks/whatsapp` | Meta verification and webhook intake |

Execution routes include `POST /tasks/:id/run`, `/pause`, `/resume`, `/cancel`, `/retry`, and `GET /tasks/:id/events`. Google OAuth callback is `GET /oauth/google/callback` and uses the short-lived state + PKCE verifier created by the authenticated connect route. The worker must be running for queued task steps to execute.

## Development commands

```bash
npm run typecheck
npm test
npm run build
```

## Built-in execution tools

The server registry exposes `memory.search`, `memory.save`, `task.list`, `gmail.search`, `gmail.create_draft`, `gmail.send`, `calendar.list_events`, and `calendar.create_event`. Search/list tools are read-only. Draft creation, sending, memory writes, and Calendar writes always require approval. Every model-proposed tool ID and input is validated against the registry; backend permissions and Google connection scopes are checked again at execution time. Unknown tools and unsupported `cloud_browser` / `windows_local` steps remain manual. There is no arbitrary shell, script, browser, or Windows action execution in this release.

Task steps are claimed through PostgreSQL row locks and expiring leases. The worker persists step output/checkpoints and a task event timeline. Only idempotent built-in tools can be replayed after an interruption; ambiguous non-idempotent work is marked failed for manual review. Expired approvals block their step and pause the task.

## Security notes

- API-token bootstrap is for the current single-owner alpha. Put the API behind TLS before exposing it beyond localhost.
- Keep provider and WhatsApp credentials in the API process environment or a managed secret store.
- The UI stores only the KAAL workspace token in session storage, not provider keys.
- Every memory/task/device query is scoped to the bootstrapped workspace on the server.
- Device pairing codes are one-time and expire after five minutes; only the capability list authorized when the code is created is transferred to the device.
- Approval hashes bind decisions to the exact task-step proposal and tool input. Approved registered Google connector actions are queued for the worker; they are not reported complete until Google's API returns success and KAAL stores the result.
- No unrestricted remote shell is exposed. Local computer execution and isolated cloud browser execution are not implemented yet.
- Inbound WhatsApp messages are accepted only after webhook signature validation; unknown contacts are ignored.
- A WhatsApp send timeout is not blindly retried because Meta may already have accepted the request.

See [Security model](docs/SECURITY.md), [Architecture](docs/ARCHITECTURE.md), and the source [SRS](docs/SRS.md).

## Status and next milestones

See [Implementation status](docs/IMPLEMENTATION_STATUS.md) and [Roadmap](docs/ROADMAP.md). The SRS remains the product source of truth; implementation status is tracked separately and must be evidence-based.
