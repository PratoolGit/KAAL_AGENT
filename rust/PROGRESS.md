# KAAL Rust rebuild — progress

Updated: 2026-12-26 · version 0.4.0 (next: 0.5.0)

## 0.4.0 — UI/UX Polish, Accessibility, Mobile Fixes & Persistence Hardening (Dec 2026)

- **Chat & persistence**: Fixed `execute`/`plan`/`autonomous` chat turns not persisting user/assistant messages to SQLite (`apps/api/src/routes.rs`); added mobile threads drawer, thread pin/rename (`PATCH /api/conversations/{id}`), delete confirmation modal, keyboard-accessible thread rows, smart auto-scroll with **Latest** pill, auto-growing textarea, stream error recovery (Retry / Restore / Dismiss), real `pause` icon, loading skeletons, and memoized `MessageItem` rendering.
- **Automations & Memory**: Added `PATCH /api/automations/{id}` with Active/Paused toggle and live JSON/trigger validation; added Memory tags editing, blank-content rejection (`POST`/`PATCH /api/memory`), and persisted `kind` + `content_hash` in `Database::update_memory`.
- **Tasks, Activity, MCP, Agents & Settings**: Fixed Tasks stat-strip count/filter mismatch (`Active` & `Failed / Stopped`), added Activity Refresh/Export/Retry, added MCP strict stdio/HTTP validation and per-server busy guards, unlocked Settings Voice selector for local/OpenAI TTS, added inline blur validation for Daily budget & Max context tokens, added validated `<form>` modals, and added `ConfirmModal` across destructive actions.
- **Accessibility & mobile (`390×844`)**: Fixed `App.tsx` Rules of Hooks crash (`useMemo` above early returns), added `useFocusTrap` for modals/drawer, skip link, dynamic `document.title`, WCAG AA `--dim` contrast in dark/light themes, `forced-colors` focus outline, `TableWrap` with `scope="col"`, responsive `.stat-strip.cols-3/4/5`, `.panel-head` wrapping, scrollable `.segmented` tablists, `.hide-sm`, and touch-visible row actions.
- **Tests & QA**: Verified with 40/40 frontend tests (`vitest`), `tsc --noEmit`, `tsc -b && vite build`, `cargo fmt --check`, `cargo clippy --workspace --exclude kaal-desktop --all-targets -- -D warnings`, 354/354 Rust workspace tests (`--exclude kaal-desktop`), and live desktop (`1280×800`) + mobile (`390×844`) browser QA against `kaal-api` + `mock-provider.py`.

## Critical UI, Voice Output, App Emblem & Consumer OAuth Repair (Dec 2026)

- **App emblem (`rust/apps/desktop/src-tauri/icons/*`, `rust/apps/web/public/{kaal-icon.png,favicon.png}`, `index.html`, `App.tsx`, `Chat.tsx`, `Wizard.tsx`, `styles.css`)**: Generated full Tauri icon set (`32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, multi-size `icon.ico`) plus web favicon and avatar from the uploaded futuristic KAAL emblem; harmonized default dark theme and orb tokens subtly with its `#07080D` obsidian base and violet `#A855F7` → cyan `#00D4FF` accent.
- **Nocturne design system (`styles.css`, `KaalOrb.tsx`, `Home.tsx`, `Chat.tsx`, `Live.tsx`, `icons.tsx`, `docs/UI_REDESIGN.md`)**: Command-center Home, unboxed 760px editorial Chat, collapsible rail (`Ctrl+B` / `⌘B`), harmonic SVG orb, and Lucide-style stroke icons.
- **Voice output & free local TTS (`crates/kaal-voice/src/local_tts.rs`, `apps/api/src/routes.rs`, `apps/web/src/voice/{speech.ts,player.ts}`, `Chat.tsx`, `Live.tsx`, `Settings.tsx`)**: Added backend offline synthesis via auto-discovered **Piper TTS** and hidden-window **Windows SAPI** (UTF-8 text strictly on stdin, `CREATE_NO_WINDOW`, no shell interpolation). Exposed `localTts` at top level of `/api/voice/status` (preserving existing `capabilities.providers` contract). Fixed `/api/live/speak` and `/api/voice/synthesize` fallback chain (`OpenAI → Piper → Windows SAPI → { useSystemTts: true }`). Replaced broken `new Audio("data:...")` paths with singleton `voicePlayer` + `useVoicePlayback()` featuring Markdown stripping, sentence chunking, Blob URL cleanup, zero overlapping playback, Pause/Resume/Stop controls, and speaking/loading/error indicators.
- **Consumer-first OAuth UX (`GoogleAccount.tsx`, `Integrations.tsx`, `docs/PRODUCTION_OAUTH.md`)**: Removed raw `Client ID` / `Client Secret` fields from default user-facing screens; tucked self-hosted/developer credentials behind collapsed **Advanced** disclosures and documented centralized OAuth broker architecture and provider verification requirements. No hardcoded secrets.

## UI/UX transformation, approvals, task control & security hardening (Dec 2026)

- **Design system & Figma**: Created Figma file `KAAL Design System & Concepts` with token collections (`KAAL Primitives`, `KAAL Color`, `KAAL Layout`) and three visual direction concepts (`Obsidian Atelier`, `Quartz Minimal`, `Copper Studio`), plus an interactive Dark/Light preview.
- **Multi-theme & Light mode (`rust/apps/web/src/theme.ts`, `styles.css`, `index.html`, `Settings.tsx`)**: All three concepts plus Light/Dark mode are switchable in Settings and the Command Palette.
- **Shell & productivity (`App.tsx`, `CommandPalette.tsx`, `ui.tsx`, `icons.tsx`)**: Grouped sidebar navigation with responsive mobile drawer, `Ctrl+K` / `⌘K` Command Palette, Approvals & Notifications slide-over drawer, `ErrorBoundary`, `Escape`-key modal dismissal, and missing icons (`info`, `alert`, `sun`, `moon`, `bell`, `menu`, `download`, etc.).
- **Chat (`Chat.tsx`, `Markdown.tsx`, `Markdown.test.tsx`)**: Zero-dependency XSS-safe Markdown & code-block renderer with copy buttons, tables, conversation search, Markdown export, copy confirmation, read-aloud, retry, deep-linked thread selection from Home, and inline Approval cards.
- **Dashboard (`Home.tsx`)**: Real `/voice/status` check, pending-approval banner with Approve/Deny controls, actionable quick-action cards, scheduled-automation count, and deep-linking into exact conversations.
- **Onboarding (`Wizard.tsx`)**: Fixed Step 1 Back button bug (`setStep(2)` → `setStep(0)`), upgraded to a 4-step wizard (Welcome → Provider Cards → Voice & Privacy → Autonomy), and wired auto-onboarding + Settings "Re-run setup wizard".
- **Tasks & Activity (`Tasks.tsx`, `Activity.tsx`)**: Search, status/category filters, failures-only toggle, live auto-polling, inline approval controls, Cancel, Re-run, and Delete actions.
- **Bug fixes (`Integrations.tsx`, `Settings.tsx`)**: Fixed stale closure in OAuth polling, replaced per-render `new SystemSpeaker()` with `useRef`, eliminated keystroke-spam `PATCH /settings` calls by buffering text/number inputs and saving on blur, and added integration catalog search.
- **API & desktop security (`routes.rs`, `tasks.rs`, `src-tauri/src/lib.rs`, `tauri.conf.json`, `api.ts`)**: Added `PATCH /api/conversations/{id}`, `POST /api/tasks/{id}/cancel`, and `DELETE /api/tasks/{id}`; moved `minimize_to_tray()` to read Tauri managed `Arc<AppState>` in-process; scrubbed `?token=` from the URL bar after storing in `sessionStorage`; replaced `"csp": null` with a loopback-scoped CSP.

## Google account sign-in — implemented, tests green, live-account check pending

Native desktop Google OAuth replaces the in-app consent window for every Google
provider:

- `apps/api/src/google_oauth/` — authorization code + PKCE (S256), single-use
  256-bit state, ephemeral `127.0.0.1` loopback callback, default-browser launch,
  timeout/cancel/denial handling, userinfo identity check, incremental scopes,
  vault persistence, refresh, revocation and disconnect.
- `apps/api/src/routes.rs` — `/api/google/*` (account, client, connect, per-service
  authorize, flow status/cancel, refresh, disconnect). The legacy embedded-window
  OAuth endpoint now refuses Google kinds.
- `crates/kaal-integrations/src/google.rs` — a connector refuses to build when the
  account's `granted_scopes` lacks its scope, so tools cannot run unauthorized.
- `apps/web/src/views/GoogleAccount.tsx` — connected-account panel: email, status,
  per-service authorization, granted permissions, disconnect/reconnect, client id
  configuration.
- `docs/GOOGLE_ACCOUNT.md` — Cloud setup, scope table, API, token lifecycle,
  troubleshooting.

| Check | Result |
| --- | --- |
| `cargo test --workspace --exclude kaal-desktop` | 352 passed, 0 failed |
| `cargo clippy --workspace --exclude kaal-desktop --all-targets -- -D warnings` | clean |
| `cargo fmt --all --check` | clean |
| Frontend `tsc --noEmit` / `vitest run` / `vite build` | pass / 23 passed / pass |
| Google suite (`google_oauth` unit + API + connector + panel) | 43 + 13 + 5 + 5 |
| Live Google account (real client id, real consent) | **not run here** — needs a Desktop OAuth client; follow `docs/GOOGLE_ACCOUNT.md#manual-smoke-test-needs-a-real-client-id` |
| Windows installer build | covered by `windows-installer.yml` on push to `main` |

`kaal-desktop` is excluded locally because the Linux container has no
WebKitGTK/Tauri system packages; `rust-ci.yml` builds it on `ubuntu-latest` and
`windows-latest`.

## 0.2.0 — released

Published: <https://github.com/PratoolGit/KAAL_AGENT/releases/tag/v0.2.0> (run 50612362601, tag `v0.2.0`, commit on `main`).

| Artifact | Size | Verified |
| --- | --- | --- |
| `KAAL_0.2.0_x64-setup.exe` (NSIS) | 6.34 MB | built on `windows-latest`, uploaded by the workflow |
| `KAAL_0.2.0_x64_en-US.msi` (WiX) | 8.99 MB | built on `windows-latest`, uploaded by the workflow |
| `KAAL-Portable-x64.zip` | 8.94 MB | downloaded and inspected: `KAAL.exe` (x86-64 PE, subsystem 2 = GUI, no console), `resources/web-dist/` with the 0.2.0 bundle, `LICENSE`, `README.md` |

### What 0.2.0 adds

- Nine specialized agent roles with least-privilege tool scoping in Rust
  (`crates/kaal-agent/src/roles.rs`), `GET /api/agents`, and an optional `agent`
  field on `POST /api/chat`.
- Chat role picker and an Agents delegation panel with a live run log.
- Repaired `App.tsx` bootstrap, so the packaged frontend builds again.
- Desktop-first startup: `KAAL.exe` is a GUI binary that boots the core, waits for it,
  then opens its own window with a per-launch token — no console, no browser, no token
  to copy.
- `tools/mock-provider.py` accepts a port argument.

### Verification for 0.2.0

| Check | Result |
| --- | --- |
| `cargo test --workspace` | 230 passed, 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo fmt --all --check` | clean |
| Frontend `tsc --noEmit` / `vitest run` / `vite build` | pass / 10 passed / pass |
| CI on PR #6 and PR #7 (ubuntu + windows) | all green |
| Live delegated run (`POST /api/chat {"agent":"research","mode":"execute"}`) | meta echoed the role, task completed and persisted |

### Branch hygiene

`main` is now the only branch. The seven merged branches (`rust-rebuild`,
`main-agentic`, `release-0.2.0`, `feat/task-evidence-summaries`,
`native-windows-audio-discovery`, `voice-provider-fallback-ui`,
`voice-vad-barge-in-orchestration`) were deleted after their PRs merged.


## Verified state

| Item | Status |
| --- | --- |
| Workspace build (`cargo build --release`) | pass |
| `cargo fmt --all --check` | pass |
| `cargo clippy --workspace --all-targets -- -D warnings` | pass, 0 warnings |
| `cargo test --workspace` | 230 passed, 0 failed |
| Frontend `tsc --noEmit` | pass |
| Frontend `vitest run` | 10 passed |
| Frontend `vite build` | pass (296 KB JS, 17 KB CSS) |
| Core API smoke test (providers, discovery, SSE chat, memory, automations) | pass |
| Browser UI smoke test (Home, Chat stream, Tasks, Automations) | pass |
| Windows installer build | pass on `windows-latest` (run 50612362601, v0.2.0) |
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
