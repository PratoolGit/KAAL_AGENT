# KAAL — personal AI operating assistant

KAAL is a local-first AI assistant for Windows 11 that does work rather than only chatting:
it reasons, plans, runs tools, remembers, speaks, inspects the screen, drives a browser,
talks to MCP servers, connects accounts and runs scheduled automations.

This repository is a native Rust implementation. The product is a single Tauri 2 window
backed by an in-process Rust core — no Python, Node, Docker, Postgres or Redis at runtime.

## Highlights

- **Rust core** — 17 crates, typed models, structured errors, async throughout.
- **Local-first** — SQLite (WAL) + FTS5; everything except model calls works offline.
- **Bring your own model** — OpenRouter, OpenAI, Anthropic, Google AI Studio, Groq,
  NVIDIA NIM, any OpenAI-compatible endpoint, local endpoints.
- **Automatic routing** — capability, cost and reliability scoring with budgets and
  optional multi-model critic/judge orchestration.
- **Real agent loop** — plan, permission check, execute, verify, recover; approvals,
  cancellation, retries, persisted steps.
- **Specialized agents** — planning, research, verification, files, coding, browser,
  computer-use, data and automation roles, each with a scoped tool set and step budget.
- **Memory** — working, episodic, semantic, preference and procedural, with extraction,
  dedupe, supersession, expiry and export.
- **Voice** — works with no account: Windows voices speak, whisper.cpp transcribes
  offline, push-to-talk and hands-free Live Talk with VAD, barge-in and interruption.
- **Windows control** — screenshots, OCR, UI Automation, windows, launch, input, clipboard,
  all permission-gated and audited.
- **Browser (CDP), MCP (stdio + HTTP), integrations, automations, sync, signed updates.**

## Desktop-first, no terminal

`KAAL.exe` is a Windows GUI binary: it starts the Rust core in-process on an
ephemeral loopback port with a per-launch token, waits for the core to answer, then
opens its own window on that port. There is no console window, no browser tab, no
manual server start and no token to copy. The same UI can be opened in a browser for
development by running `cargo run -p kaal-api` and visiting the printed URL.

## Quick start

```bash
cargo build --release -p kaal-api
(cd apps/web && npm install && npm run build)
KAAL_DATA_DIR=./.kaal KAAL_PORT=12345 KAAL_TOKEN=dev \
  KAAL_WEB_DIST=apps/web/dist ./target/release/kaal-api
# open http://127.0.0.1:12345/?token=dev
```

Desktop shell: `cargo run -p kaal-desktop` (needs WebView2 and Tauri prerequisites).

## Layout

```
apps/api            axum HTTP+SSE server over the Rust core
apps/web            React 19 + TypeScript + Vite UI
apps/desktop        Tauri 2 shell (window, tray, lifecycle)
crates/kaal-core    domain models, errors, events, HTTP/clock traits, sandbox paths
crates/kaal-security  credential vault, permission policy, approvals, audit
crates/kaal-storage   SQLite migrations, repositories, FTS5, backups
crates/kaal-ai        providers, streaming, tool calls, discovery, health
crates/kaal-model-router  scoring, budgets, performance, orchestration
crates/kaal-memory    five memory kinds, extraction, retrieval, dedupe
crates/kaal-tools     sandboxed filesystem, shell, web fetch, clipboard, time, memory
crates/kaal-agent     agent loop, planning, verification, tasks
crates/kaal-voice     VAD, wake word, speech providers, session machine
crates/kaal-realtime  Live Talk loop, barge-in, events
crates/kaal-computer  Windows capture, OCR, UI Automation, input
crates/kaal-browser   Chrome DevTools Protocol client, isolated profile
crates/kaal-mcp       MCP stdio + streamable HTTP client
crates/kaal-integrations  Google, GitHub, WhatsApp Business, databases, storage, REST
crates/kaal-automation    cron/event triggers, workflow engine, history
crates/kaal-sync      offline queue, folder/HTTP providers, conflicts
crates/kaal-updater   signed manifests, Ed25519 verification
```

## Measured (Linux x86_64, release, 4 vCPU)

| Metric | Result |
| --- | --- |
| Core binary | 19 MB |
| Startup to `/api/health` | 81 ms |
| Idle RSS | 13.1 MB |
| RSS after bootstrap + 5 streamed turns | 16.2 MB |
| Frontend bundle | 424 KB JS + 54 KB CSS (123 KB + 10.3 KB gzip) |
| Rust tests | 354 across the workspace (`--exclude kaal-desktop`), passing |
| Frontend tests | 40 (App lifecycle, Chat, Tasks, Automations, GoogleAccount, Markdown, KaalOrb, UI primitives, SSE/API, speech) |

Windows figures depend on the machine; the same paths run in CI on `windows-latest`.
See `PROGRESS.md` for verified status.

## Voice

| Path | Needs | Status |
| --- | --- | --- |
| Speech out | anything | Windows voices through WebView2 `speechSynthesis`, selectable, with rate and volume |
| Speech in — webview | Chrome/Edge | works in the dev server, absent in WebView2 (detected at runtime) |
| Speech in — local | whisper.cpp + a ggml model | offline, set the paths in Settings → Voice |
| Speech in/out — cloud | an OpenAI key | optional |

The UI asks the webview which voices exist and asks the backend what it can probe,
then shows only what would really run. `GET /api/voice/status` returns that merged
answer; a provider is never advertised as available when it is not installed.
Live Talk is a real loop (listen → silence → transcribe → answer → speak → listen)
with barge-in, and Settings → Voice holds the voice, speed, volume, mode switches
and device choice, all persisted in SQLite. Details: `docs/VOICE.md`.

## Integrations

Account connections are verified before they count as connected, and a verified
connection is what registers the connector's actions as agent tools:

- **Google account**: native OAuth 2.0 + PKCE in your default browser with an
  ephemeral loopback redirect. Connecting asks only for name, email and picture;
  Gmail, Drive, Calendar and Sheets are authorized one at a time afterwards
  (`/api/google/*`). See [Google account](docs/GOOGLE_ACCOUNT.md).
- **Other sign-ins**: OAuth with PKCE for OneDrive and Dropbox
  (`/api/integrations/oauth/start` → provider → `/callback`), or a pasted token for
  GitHub, WhatsApp Business, MongoDB, PostgreSQL and custom REST. Google is never
  authorized in an embedded window.
- **Secrets**: only in the OS credential vault; SQLite keeps the key name, the API
  returns `hasCredential`, settings that look like credentials are dropped, and
  errors are redacted.
- **States**: connected, expired, error, disconnected, disabled — derived from the
  last real verification call, never from saving a form.
- **Lifecycle**: test, reconnect, disconnect (keeps the config, revokes the secret,
  unregisters the tools) and remove. `POST /api/google/disconnect` also revokes the
  grant at Google.
- **Tools**: each action carries a risk level; write actions need approval below
  `execute` autonomy. Setup steps per provider are in the app and in
  `docs/INTEGRATIONS.md`.

No connector was exercised against a live provider account in this environment
(no credentials). Every connector path, the OAuth state machine and the whole
connect → verify → tools → disconnect lifecycle are covered by tests against stub
providers that speak the documented REST shapes.

## Configuration

| Variable | Purpose |
| --- | --- |
| `KAAL_DATA_DIR` | Data folder (SQLite, logs, workspace). Default: OS app-data `KAAL` |
| `KAAL_PORT` | HTTP port for the core |
| `KAAL_TOKEN` | Bearer token required by every route except `/api/health` |
| `KAAL_WEB_DIST` | Built frontend to serve |
| `KAAL_BIND` | Bind address for development containers (default `127.0.0.1`) |
| `KAAL_APP_EXE` | Executable registered for Windows start-at-login |
| `KAAL_UPDATE_ENDPOINT`, `KAAL_UPDATE_PUBKEY` | Signed update manifest and Ed25519 key |

API keys never enter SQLite: Windows Credential Manager on Windows, AES-GCM file vault
elsewhere. See `docs/SECURITY.md`.

## Docs

`docs/ARCHITECTURE.md`, `docs/AI_ENGINE.md`, `docs/VOICE.md`, `docs/COMPUTER_CONTROL.md`,
`docs/MCP.md`, `docs/INTEGRATIONS.md`, `docs/DATABASE.md`, `docs/DEVELOPMENT.md`,
`docs/BUILDING.md`, `docs/RELEASING.md`, `docs/SECURITY.md`, `CONTRIBUTING.md`.

## License

MIT — see `LICENSE`.
