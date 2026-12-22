# Changelog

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
