## 0.2.0 — agentic expansion on main

- `main` is the single development branch; the Rust rebuild and the desktop startup
  work were merged from `rust-rebuild` (PR #5) and the roles work from `main-agentic`.
- Added `crates/kaal-agent/src/roles.rs`, `GET /api/agents`, role-scoped chat.
- Fixed the `App.tsx` parse break that made the packaged UI fail to build.

# KAAL Rust rebuild — progress

Updated: 2026-12-20 · version 0.1.0

## Verified state

| Item | Status |
| --- | --- |
| Workspace build (`cargo build --release`) | pass |
| `cargo fmt --all --check` | pass |
| `cargo clippy --workspace --all-targets -- -D warnings` | pass, 0 warnings |
| `cargo test --workspace` | 225 passed, 0 failed |
| Frontend `tsc --noEmit` | pass |
| Frontend `vitest run` | 10 passed |
| Frontend `vite build` | pass (296 KB JS, 17 KB CSS) |
| Core API smoke test (providers, discovery, SSE chat, memory, automations) | pass |
| Browser UI smoke test (Home, Chat stream, Tasks, Automations) | pass |
| Windows installer build | pass on `windows-latest` (run 50602830866) |
| Release `v0.1.0-rc.2` assets | `KAAL_0.1.0_x64-setup.exe` 6.2 MB, `KAAL_0.1.0_x64_en-US.msi` 8.9 MB, `KAAL-Portable-x64.zip` 8.8 MB |

## Measured performance (Linux x86_64 release, 4 vCPU)

| Metric | Value |
| --- | --- |
| `kaal-api` binary | 19 MB |
| Startup to `/api/health` OK | 81 ms |
| Idle RSS | 13.1 MB |
| RSS after bootstrap + 5 streamed turns | 16.2 MB |
| Frontend dist | 324 KB total |

## Milestones

- **M1** Existing TypeScript KAAL inspected and preserved in `KAAL_AGENT/` as reference.
- **M2** Cargo workspace: `kaal-core`, `kaal-security`, `kaal-storage`, axum `apps/api`,
  React `apps/web`, Tauri `apps/desktop`.
- **M3** UI: Home, Chat, Live Talk, Tasks, Agents, Memory, Integrations, MCP, Automations,
  Activity, Settings, first-run wizard; streaming chat, tool cards, task timeline,
  permission matrix, empty/loading/error states.
- **M4** `kaal-ai`: OpenRouter, OpenAI, Anthropic (native dialect), Google AI Studio, Groq,
  NVIDIA NIM, OpenAI-compatible and local endpoints; SSE streaming, tool calls, discovery,
  health checks, retry/backoff, normalized errors.
- **M5** `kaal-model-router`: capability gating, cost/latency/reliability scoring, budgets,
  performance tracking, critic/judge orchestration.
- **M6** `kaal-agent` + `kaal-tools`: plan → permission → execute → verify → recover,
  ask/plan/execute/autonomous modes, approvals, cancellation, persisted steps, sandboxed
  filesystem, destructive shell blocking, web fetch with untrusted fencing.
- **M7** `kaal-memory`: five kinds, extraction, FTS5 retrieval, dedupe, supersession,
  expiry, export.
- **M8** `kaal-voice` + `kaal-realtime` + web speech: VAD, wake word, push-to-talk,
  hands-free Live Talk, barge-in, OpenAI transcription and synthesis.
- **M9** `kaal-computer`: GDI capture, OCR via vision model, window listing, UI Automation
  read/invoke, launch, type, keys, mouse, clipboard; permission categories and audit.
- **M10** `kaal-browser`: CDP client, isolated profile, navigation, extraction, forms,
  screenshots, downloads.
- **M11** `kaal-mcp`: stdio and streamable HTTP, discovery, trust flags, namespaced tools,
  reconnect.
- **M12** `kaal-integrations`: Google Drive/Calendar/Gmail/Sheets, GitHub, WhatsApp Business,
  MongoDB, PostgreSQL, OneDrive, Dropbox, generic REST; vault-backed credentials and real
  verification calls.
- **M13** `kaal-automation`: cron, interval, event and manual triggers, conditional steps,
  retries, cancellation, run history, notifications; runs without the chat UI.
- **M14** `kaal-sync`: offline queue, folder and HTTP providers, conflict reporting,
  no silent overwrites.
- **M15** Security and performance: Windows Credential Manager, AES-GCM dev vault,
  permission policy, approvals, audit JSONL, secret redaction, prompt-injection fencing,
  Ed25519 signed updates; lazy startup and bounded channels.
- **M16** Tests and docs: 225 Rust tests, 10 frontend tests, end-to-end API tests with a
  stub provider; full doc set in `docs/`.
- **M17** Installers: NSIS, MSI and the portable zip were built on `windows-latest`
  and attached to the `v0.1.0-rc.2` prerelease.
- **M18** Release: `v0.1.0-rc.2` published as a prerelease with all three artifacts.
  The release is unsigned and was not installed on a clean Windows VM yet.

## Known limitations

- Windows CI now compiles, lints and tests the Windows-only paths, and produced the
  installers, but no one has installed them on a real Windows 11 machine yet.
- Screen capture uses GDI; Windows Graphics Capture is not wired yet.
- Integration connectors were tested against stubs, not live accounts (no credentials).
- The Tauri desktop window was not launched here (no display server); the same frontend
  and core were verified through the browser and the release binary.
- Installer artifacts are unsigned; Authenticode secrets are not configured.

## Next steps

1. Run `windows-build.yml` on a tag and attach artifacts to the release.
2. Verify installer, upgrade, uninstall and portable behaviour on a clean Windows 11 VM.
3. Live-test the Google, Dropbox, OneDrive, MongoDB and Postgres connectors.
