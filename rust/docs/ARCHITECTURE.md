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
- Steps persist in `task_steps`; a task is only complete when verification passes.
- Proposed, running, succeeded and failed steps are distinct states in API and UI.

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
