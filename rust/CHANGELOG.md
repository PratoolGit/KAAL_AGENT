# Changelog

## 0.5.0

### Added — KAAL NOVA Dual-Brain, Companion, Browser & Safety Kernel

- **Safety kernel (`kaal-core`, `kaal-security`, `kaal-memory`, `kaal-api`)**:
  - SHA-256 hash-chained `FileAuditLog` with `verify_chain()`, redacted `target` & `detail`, `sync_data()` durability, bounded 1 MiB tail reads, and oversized trailing-line protection.
  - Extended secret redaction for Google API keys, Google OAuth tokens, MongoDB/PostgreSQL URI passwords, JSON token fields (`refresh_token`, `client_secret`, `access_token`), and PEM private key blocks — plus secret redaction on memory ingest (`remember()` & multi-line-safe `extract()`).
  - Hardened `POST /api/approvals/{id}` with canonical `action_hash` verification (stored + client-supplied), `Deny`-policy re-evaluation, terminal task guards, destructive command defense-in-depth, and single-shot execution.
  - Loopback IPv6-safe `Host` (DNS rebinding) & `Origin` (CSRF) validation in `authorize()`.
  - Crash recovery (`recover_unfinished_tasks()` on bootstrap leaves `awaiting_approval` intact and marks orphaned active tasks `failed`).
  - Live `CancellationToken` tracking and `POST /api/stop` emergency stop wired across the topbar, Command Palette, `Ctrl/Cmd+Shift+Esc`, and Tauri tray menu.
- **Dual-brain agent & BUA Dive patterns (`kaal-agent`, `kaal-api`)**:
  - Deterministic zero-LLM **System 1** command router (`system1.rs`) and `POST /api/system1/route`.
  - **3-turn no-progress detector** (`progress.rs`) and `max_duration` budget in `AgentRuntime::run`.
  - Live **SteeringController** (`steering.rs`) wired to `POST /api/agent/{steer,pause,resume,takeover}` and `GET /api/agent/status`.
- **Browser Agent & live Chrome CDP verification (`kaal-browser`, `kaal-api`, `kaal-web`)**:
  - Fixed real Chrome CDP target discovery (`/json/version` → `/json/list` page target and propagated `Page.enable` / `Runtime.enable` errors).
  - Ephemeral loopback debug port (`0` default + `allocate_loopback_port`), RAII `ChildGuard` orphan cleanup, `validate_url`, tag-breakout-safe `fence_page_snapshot`, `is_consequential_action`, and live headless **Google Chrome 158** E2E test (`tests/chrome_e2e.rs`).
  - Added **Browser Agent** UI screen (`views/Browser.tsx`) and API routes (`/api/browser/{status,open,close}`).
- **Computer use foundations (`kaal-computer`, `kaal-web`)**:
  - Compact UIA tree with stable short IDs & diffing (`compact.rs`), local **96×54 BT.601 luma settle detector** (`motion.rs`), zero-LLM semantic waits (`wait.rs`), and multi-monitor negative-coord DPI helpers.
  - Argument-scoped policy checks across all `ComputerService::run` call sites and `ClipboardTool` (without leaking clipboard secrets).
  - Added honest **Computer Use** UI screen (`views/Computer.tsx`) and draggable **Floating Companion** overlay (`components/CompanionOverlay.tsx`).
- **Voice, MCP, Integrations & Desktop hardening**:
  - `VoiceSession` `muted` suppression & `turn_id` barge-in invalidation + `docs/nova/VOICE_HARDWARE_TEST.md`.
  - `CREATE_NO_WINDOW` and `kill_on_drop(true)` across shell, MCP stdio, computer launch, browser headless, whisper.cpp, and Piper/SAPI TTS.
  - HTTP MCP vaulted `SecretString` Bearer forwarding (both `send_http` and `notify`), canonical `tool_definition_hash`, and `mcp:<server>:<tool>` output fencing.
  - Argument-scoped `PermissionPolicy` rules for `AppLaunch`, `InputControl`, and `Browser`; remote TLS enforcement for MongoDB/PostgreSQL; constant-time WhatsApp `verify_token`.
  - `kaal-desktop` single-instance PID lockfile guard (`kaal.lock`), Windows startup error `MessageBox`, and tray **Emergency Stop**.
- **Blood Gate 1 & Gate 2 (`docs/nova/BLOOD_ASSESSMENT.md`, `rust/blood/kaal_leaf/`)**:
  - Empirical Gate 1 assessment of `anomalyco/blood` `v0.0.26` (**CONDITIONAL GO**, Linux verified, Windows ABI pending).
  - Standalone optional Gate 2 package with `kaal_leaf_system1_classify` & `kaal_leaf_secret_scan` (**111 KB** `BLOOD_CPU=x86-64`, 4/4 Blood tests, 54/54 differential parity vectors).

### Fixed — UI/API Contracts & Security Hygiene

- Fixed `Settings.tsx` `routingMode` enum mismatch (`economy` / `quality`), `Tasks.tsx` `step.result`/`succeeded`/`verifying`, `Activity.tsx` outcome classification, `Live.tsx` camelCase `VoiceCapabilities`, `Agents.tsx` all 12 `PermissionCategory` values, and `actionHash` binding on all 4 approval surfaces.
- Replaced literal synthetic Google API key, OAuth token, and DB credential strings in `kaal-core/src/text.rs` unit tests with dynamically assembled strings to resolve GitHub secret scanning alerts #1 and #2 without weakening test coverage.

### Changed

- Version bumped to `0.5.0` across `rust/Cargo.toml`, `rust/apps/web/package.json`, `rust/apps/web/package-lock.json`, and `rust/apps/desktop/src-tauri/tauri.conf.json`.
- Cleaned obsolete iteration reports under `docs/design/` (retaining `KAAL-ASSET-LICENSES.md`) and legacy `docs/IMPLEMENTATION_STATUS.md`.
- Redesigned root `README.md` with badges, download table, Mermaid architecture diagram, honest capability matrix, collapsible quickstart/security sections, and full docs index.

## 0.4.0

### Added — UI/UX & Accessibility

- **Obsidian Workstation / Nocturne design polish**: Upgraded 4-step surface ladder with dark/light parity, WCAG AA `--dim` text contrast (`#828b9e` dark, `#5f6778` light), crisp `forced-colors` focus indicators, light-mode theme preview parity, skip-to-main-content link, and dynamic per-view `document.title`.
- **Focus management & reusable primitives (`ui.tsx`)**: Added `useFocusTrap` (initial focus, `Tab`/`Shift+Tab` cycling, focus restore on close) to `Modal` and the Inbox & Approvals drawer; added reusable `ConfirmModal` for destructive actions (conversations, tasks, memories, automations, MCP servers, providers, integrations); added `Field` inline error alerts (`role="alert"` + `aria-invalid`); added keyboard-scrollable `TableWrap` with `scope="col"` headers.
- **Chat workspace (`Chat.tsx`)**: Added responsive mobile threads drawer, conversation pin/unpin and inline rename (`PATCH /api/conversations/{id}`), delete confirmation modal, keyboard-accessible thread rows, smart auto-scroll with **Latest** jump pill, auto-growing composer textarea, loading skeletons, inline stream error recovery (**Retry** / **Restore to composer** / **Dismiss**), real `pause` icon for speech playback, and memoized `MessageItem` rendering to prevent re-rendering message Markdown ASTs during streaming.
- **Memory (`Memory.tsx`)**: Added comma-separated tag editing for create and edit flows, loading skeletons, error retry banner, inline blank-content validation, clear-filters action, disambiguated edit/delete labels, and delete confirmation modal.
- **Automations (`Automations.tsx`)**: Added live Active/Paused `Toggle` wired to new `PATCH /api/automations/{id}`, live JSON validation for step arguments, cron/event trigger validation, expand/collapse run history toggle, per-job running indicator, loading/error retry states, and delete confirmation modal.
- **Activity Center (`Activity.tsx`)**: Added Refresh button, JSON export, error retry banner, `aria-pressed` feedback, and consistent failure counts across executions and security audit events.
- **MCP & Agents (`Mcp.tsx`, `Agents.tsx`)**: Added strict stdio command / HTTP URL validation, per-server busy guards for Start/Stop/Reconnect, loading/error retry states, delete confirmation, accessible `TableWrap`, and clear-filter actions.
- **Settings & Live Talk (`Settings.tsx`, `Live.tsx`, `Wizard.tsx`)**: Unlocked the Voice selector in Settings when local TTS or OpenAI TTS is available (matching Live Talk); added inline blur validation for Daily budget & Max context tokens; converted Add AI provider and Wizard Step 1 modals to validated `<form>` submissions; added `ConfirmModal` for provider removal; added `aria-live="polite"` transcript announcements and stale-error clearing on Live Talk.
- **Mobile responsiveness (`390×844`)**: Replaced inline `gridTemplateColumns` overrides with responsive `.stat-strip.cols-3/4/5` classes; added `.hide-sm`, wrapped `.panel-head` cleanly, made `.segmented` tablists horizontally scrollable without clipping, kept hover-only row actions visible on touch devices (`@media (hover: none), (max-width: 768px)`), fixed `.home-shell::before` negative inset overflow, and hid the topbar model pill on narrow phones.
- **App emblem, local TTS & consumer OAuth UX**: Full icon set generated from the KAAL emblem, backend offline synthesis fallback (OpenAI → Piper → Windows SAPI → browser system voice) with singleton `voicePlayer`, and consumer-first Google/OAuth screens with developer credentials tucked behind Advanced disclosures.

### Fixed — Core & API

- **Execute/Plan/Autonomous chat persistence (`apps/api/src/routes.rs`)**: Non-`ask` chat turns previously ran `AgentRuntime::run` without saving user or assistant messages to SQLite, leaving threads at `0 messages` and blank when reopened. Both user prompts and assistant replies/plans are now persisted in `messages` (and indexed by FTS5).
- **Rules of Hooks crash (`App.tsx`)**: Moved `useMemo<ViewProps>` above conditional early returns so transitioning from loading to ready never throws a React hook ordering error.
- **Automation toggle endpoint (`apps/api/src/routes.rs`)**: Added `PATCH /api/automations/{id}` to pause/resume or update automations with cron/job validation and recomputed `next_run_at`.
- **Memory validation & persistence (`apps/api/src/routes.rs`, `crates/kaal-storage/src/repos/memory.rs`)**: Trimmed and rejected blank/whitespace-only content on `POST /api/memory` and `PATCH /api/memory/{id}`, persisted `tags` updates in `PATCH /api/memory/{id}`, and updated `kind` and `content_hash` in `Database::update_memory`.
- **Tasks stat-strip filter mismatch (`Tasks.tsx`)**: Grouped `running`/`planning`/`pending` under **Active** and `failed`/`cancelled` under **Failed / Stopped** so stat-strip counts always match displayed rows.
- **Graceful shutdown & TTS safety**: Wired `AppState::shutdown()` into Tauri tray Quit / exit to stop the scheduler and MCP stdio child processes cleanly; sanitized OpenAI TTS voice IDs.

### Changed

- Version bumped to `0.4.0` across `rust/Cargo.toml`, `rust/apps/web/package.json`, and `rust/apps/desktop/src-tauri/tauri.conf.json`.
- Updated `rust/docs/RELEASING.md` to reference `.github/workflows/rust-windows-build.yml`, and updated root `README.md`, `rust/README.md`, `rust/PROGRESS.md`, and `rust/docs/ARCHITECTURE.md`.

## 0.3.0

### Fixed — integrations

- Rewrote the OAuth machinery behind Google, OneDrive and Dropbox: a shared
  `OAuthCredential` + `TokenCache` refreshes access tokens shortly before expiry
  instead of failing after an hour, and never logs or `Display`s a token.
- Browser sign-in now actually works end to end: `POST /api/integrations/oauth/start`
  creates a single-use PKCE flow, `GET /api/integrations/oauth/callback` exchanges
  the code, writes the refresh token to the OS vault, verifies the account and only
  then marks it connected. Unknown or reused `state` values are refused.
- Google Sheets configuration is validated like the other Google connectors; the
  earlier build accepted an empty client id and failed later with an opaque error.
- Verification, tool registration and status events are now one code path
  (`verify_and_record_state`), so disconnect, credential rotation and failed tests
  all update the agent's tool registry immediately.
- Added `ToolRegistry::unregister_prefix` so a disconnected integration can never
  leave callable tools behind.
- The integration list exposes a derived `status` (`connected`, `expired`, `error`,
  `disconnected`, `disabled`), the real action names and `hasCredential`, and never
  returns a secret.

### Fixed — voice

- `kaal-voice` failed to compile without `tempfile` in its dependency list; the
  local whisper provider and its timestamp stripping are now covered by tests.
- `POST /api/voice/transcribe` accepted any unknown provider name and silently fell
  back to the cloud. It now resolves `auto` (local model first, then cloud), and
  refuses the webview recognizer and unknown names with actionable messages.
- `GET /api/voice/status` reported providers that could not run. Capabilities are
  now merged from the webview flags, the local probe and the stored key, and a
  provider is only `available` when it would really work.
- Live Talk is a real loop: silence detection, session recovery, barge-in that turns
  the interruption into the next utterance, a level meter, device selection and
  honest "no recognizer" states. Push-to-talk works with every recognizer.
- Chat gained dictation and spoken replies; Settings gained a voice picker, speed and
  volume, voice/mic tests, and local whisper paths that persist across restarts.

### Fixed — MCP

- Stopping a server left its tools callable: `stop_mcp_server` now unregisters the
  `mcp.<server>.` prefix, so the agent only sees tools of running servers.
- `POST /api/mcp` validated nothing and would try to reach an arbitrary URL. It now
  requires a name, requires a command for stdio and a URL for HTTP, and refuses
  remote plain-`http` endpoints (`kaal_mcp::check_remote_url`).
- Adding `POST /api/mcp/{id}/reconnect` and per-server `toolCount` in
  `GET /api/mcp` so the UI can show what a server actually exposes.
- `apps/api/tests/mcp.rs` drives a real stdio server through add → reconnect →
  stop → delete.

### Added — UI

- New graphite design system (`styles.css`): consistent spacing, panel headers,
  status pills, chips, timeline, segmented controls, icon tiles, skeletons and
  reduced-motion-safe entrance animations.
- Dashboard rebuilt around assistant status, active tasks, verified integrations,
  recent conversations and an activity timeline.
- Integrations rebuilt as connector cards with setup steps, status, last verification,
  test / reconnect / disconnect / remove, and an OAuth sign-in modal.
- Live Talk, Settings and Chat voice surfaces described above.
- First-run wizard is reachable again from the header once onboarding is complete.

### Changed

- Version 0.3.0 across the Rust workspace, the web package and the Tauri bundle.
- The Windows workflow publishes `v<version>-preview` from `main` instead of
  overwriting the hardcoded `v0.1.0-rc.3` tag.
- `KAAL_BIND` allows a non-loopback bind for development containers; the default is
  still loopback and every route still requires the session token.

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
