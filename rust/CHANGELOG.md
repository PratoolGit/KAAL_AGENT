# Changelog

## 0.2.0

### Added

- Nine specialized agent roles (`planner`, `research`, `verifier`, `files`, `coding`,
  `browser`, `computer`, `data`, `automation`). Roles scope the tool registry in Rust
  before the provider call, so the model never sees tools its role cannot use.
- `GET /api/agents` and an optional `agent` field on `POST /api/chat`.
- Role picker in Chat and a delegation panel with a live run log in Agents.

### Fixed

- `App.tsx` no longer fails to parse, so the packaged frontend builds.
- `tools/mock-provider.py` accepts a port argument.
- Desktop startup: GUI subsystem, core before window, bundled `web-dist` resource.

## 0.1.0

### Added

- Native Rust core (`kaal-*` crates), axum HTTP+SSE API, Tauri 2 desktop shell.
- Providers: OpenRouter, OpenAI, Anthropic, Google AI Studio, Groq, NVIDIA NIM,
  OpenAI-compatible and local endpoints with discovery, health checks and streaming.
- Automatic routing with budgets, performance tracking and judge orchestration.
- Agent loop with ask/plan/execute/autonomous modes, approvals, retries, persisted steps.
- Five memory kinds with FTS5 retrieval, dedupe, supersession, expiry and export.
- Voice: VAD, wake word, push-to-talk, hands-free Live Talk, barge-in, OpenAI speech.
- Windows computer control: screenshots, OCR, UI Automation, windows, launch, input,
  clipboard — permission-gated and audited.
- Browser automation over CDP with an isolated profile.
- MCP stdio and streamable HTTP client with trust controls.
- Integrations: Google Drive/Calendar/Gmail/Sheets, GitHub, WhatsApp Business, MongoDB,
  PostgreSQL, OneDrive, Dropbox, generic REST.
- Automation engine with cron/event/manual triggers and run history.
- Offline-first sync queue with folder/HTTP providers and conflict reporting.
- Signed updates with Ed25519 verification.
- React 19 UI: Home, Chat, Live Talk, Tasks, Agents, Memory, Integrations, MCP,
  Automations, Activity, Settings and a first-run wizard.
