# Architecture

## Process model

```
Tauri window (WebView2)
   │  HTTP + SSE on 127.0.0.1:<random port>, per-launch bearer token
   ▼
apps/api (axum) ── AppState ──┬── kaal-storage (SQLite)
   │                          ├── kaal-ai + kaal-model-router
   │                          ├── kaal-agent + kaal-tools
   │                          ├── kaal-memory
   │                          ├── kaal-mcp / kaal-integrations / kaal-browser
   │                          ├── kaal-computer (Windows APIs)
   │                          ├── kaal-automation (scheduler)
   │                          ├── kaal-sync / kaal-updater
   │                          └── kaal-security (vault, policy, audit)
   └── serves apps/web/dist and /api/*
```

The shell starts the core in-process, binds an ephemeral loopback port, generates a token,
opens the window at `http://127.0.0.1:<port>/?token=…` and installs a tray icon. No Tauri
IPC commands exist: the UI can only call the HTTP API, and the API only calls controlled
Rust services.

## Google sign-in

Google is the only OAuth provider with a purpose-built flow, because it must not
be authorized in a webview:

```
UI ──POST /api/google/connect──► apps/api
                                   ├─ bind 127.0.0.1:0        (google_oauth::callback)
                                   ├─ state + PKCE verifier   (google_oauth)
                                   ├─ open default browser    (google_oauth::browser)
   ◄── {flowId, authUrl, redirectUri}
                                   ┊
browser ──GET /oauth2callback?code&state──► loopback listener (state checked, single use)
                                   ├─ POST /token (code + code_verifier)
                                   ├─ GET  /v1/userinfo  → verified email
                                   ├─ vault: refresh token (+ per-service copies)
                                   ├─ SQLite: email, subject, scopes
                                   └─ verify each authorized service with its own API
UI ──GET /api/google/flows/{id}──► pending | succeeded | cancelled | timed_out | error
```

A service integration carries `granted_scopes`; `kaal-integrations` refuses to
build a Google connector whose scope is missing, so consent is enforced before a
tool can be registered or called. Details: `docs/GOOGLE_ACCOUNT.md`.

## Layering rules

1. `kaal-core` holds models, errors, events and I/O traits (`HttpTransport`, `Clock`).
2. Feature crates depend on `kaal-core`; cross-crate dependencies point one way.
3. `apps/api` composes crates and owns the HTTP surface.
4. The frontend never sees secrets, filesystem handles or raw OS APIs.

## Agent execution

```
request → intent → plan → permission evaluation → tool selection → execution
        → result validation → replanning → final verification → memory update → answer
```

- Modes: `ask` (no tools), `plan` (plan only), `execute` (tools under policy),
  `autonomous` (multi-step until done or limits hit).
- All chat modes persist both user prompts and assistant replies/plans to `messages` so
  threads remain intact across navigation and FTS5 search.
- Steps persist in `task_steps`; a task is only complete when verification passes.
- Proposed, running, succeeded and failed steps are distinct states in API and UI.
- Automations support pause/resume and live updates via `PATCH /api/automations/{id}`.

## Model routing

Scores candidates per task kind using capability floors, context window, cost, latency
class and recorded success. Budgets cap daily spend. Manual selection always wins.
Orchestration (parallel answers + judge) is opt-in.

## Events

`KaalEvent` values (`task.*`, `tool.*`, `automation.*`, `voice.*`) broadcast to
`/api/events` (SSE) for Activity and Live Talk.

## Sync

SQLite is the source of truth. Mutations append to `sync_queue`; providers push and pull.
Pulls never overwrite records with newer local `updated_at`; conflicts are reported.
