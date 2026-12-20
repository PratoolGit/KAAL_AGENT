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
- **Voice** — push-to-talk and hands-free Live Talk with VAD, barge-in and streaming speech.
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
| Frontend bundle | 296 KB JS + 17 KB CSS (89 KB + 4.5 KB gzip) |
| Rust tests | 200+ across the workspace, passing |
| Frontend tests | 10 (SSE client, API client, UI primitives) |

Windows figures depend on the machine; the same paths run in CI on `windows-latest`.
See `PROGRESS.md` for verified status.

## Configuration

| Variable | Purpose |
| --- | --- |
| `KAAL_DATA_DIR` | Data folder (SQLite, logs, workspace). Default: OS app-data `KAAL` |
| `KAAL_PORT` | HTTP port for the core |
| `KAAL_TOKEN` | Bearer token required by every route except `/api/health` |
| `KAAL_WEB_DIST` | Built frontend to serve |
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
