# KAAL NOVA — Phase 0 Repository Audit

- **Audit date:** 2026-12-29
- **Repository:** `https://github.com/PratoolGit/KAAL_AGENT`
- **Branch:** `main`
- **Baseline commit:** `f703b44557adbe2de28e1dd56d10b0fa5e0b4d2d` (`v0.4.0`)
- **Annotated tag:** `pre-nova-baseline` -> `f703b44557adbe2de28e1dd56d10b0fa5e0b4d2d`
- **Spec note:** The Master Execution Prompt was supplied in chat and is **not yet committed to `docs/nova/MASTER_PROMPT.md` on disk** (not a blocking missing spec).
- **Environment:** Ubuntu 24.04 Linux VM (not Windows). `kaal-desktop` cannot be compiled locally (missing WebKitGTK dev headers). Windows runtime checks (installed `KAAL_0.4.0_x64-setup.exe`, UIA/WGC, WASAPI mic/speakers, multi-monitor DPI, 8h Windows soak) cannot run on this VM.

---

## 1. Status Legend

Only four statuses are used strictly:
- `VERIFIED`: Reproducible evidence from real execution/tests on this target environment.
- `IMPLEMENTED-UNVERIFIED`: Code exists and compiles/unit-tests (or passes mocked tests), but end-to-end real behavior is unverified on target hardware/services.
- `BLOCKED`: Cannot proceed or verify due to an external/platform/owner gate.
- `NOT STARTED`: Not implemented in the codebase.

---

## 2. Canonical Codebase Confirmation

Two code generations coexist in the repository:

| Generation | Paths | Last Activity | CI / Release Role | Verdict |
|---|---|---|---|---|
| **Active Rust workstation** | `rust/` (17 library crates + `kaal-api` + `kaal-desktop` + `rust/apps/web`) | `f703b44` (2026-12-26, `v0.4.0`) | Built by `rust-ci.yml` and `rust-windows-build.yml`; published as `v0.4.0` (`KAAL_0.4.0_x64-setup.exe`, `KAAL_0.4.0_x64_en-US.msi`, `KAAL-Portable-x64.zip`) | **Canonical** |
| **Legacy TS / Fastify / PGlite** | `apps/`, `services/api/`, `packages/`, `scripts/` | Last commit touching `services/apps/packages/`: `a26741f` | Still checked by `ci.yml` (on every push/PR to `main`) and path-filtered `windows-installer.yml`; root `node_modules` is **not installed** in this VM | **Legacy (frozen / read-only unless owner retires)** |

---

## 3. Upstream Research Baseline (Re-checked via `gh api`)

| Upstream Repo | Latest Tag / Push | License | Key Assets / Notes |
|---|---|---|---|
| `anomalyco/blood` | `v0.0.26` (2026-12-28) | `MIT` | `blood-0.0.26-windows-x86_64.zip` (~127.5 MB), `blood-0.0.26-linux-x86_64.tar.gz` (~144.2 MB), `blood-0.0.26-linux-arm64.tar.gz`, `blood-0.0.26-macos-arm64.tar.gz`, `SHA256SUMS.txt`, `UPGRADE.md` |
| `AliSharjeell/BUADive` | `main` (pushed 2026-12-29T15:02:56Z) | `MIT` | `LICENSE` **is now present** (SPDX `MIT`), updating earlier research notes that questioned its presence |

---

## 4. Baseline Verification Commands & Real Output

### Rust (`rust/`)
1. `cargo fmt --all -- --check` -> **PASS** (`FMT_EXIT=0`).
2. `cargo clippy --workspace --exclude kaal-desktop --all-targets -- -D warnings` -> **PASS** (`CLIPPY_EXIT=0`).
3. `cargo test --workspace --exclude kaal-desktop` -> **PASS** (`TEST_EXIT=0`):
   - **354 passed, 0 failed, 0 ignored** across **44 test suites** (25 non-zero suites, 19 doc-test suites with 0 tests).
   - Compiler/manifest warning observed:
     ```text
     warning: unused dependency `kaal-ai`
     warning: `kaal-updater` (manifest) generated 1 warning
     ```
   - Source: `rust/crates/kaal-updater/Cargo.toml` lists `kaal-ai.workspace = true`.
4. `kaal-desktop` compile/test -> **BLOCKED** locally on Ubuntu VM (missing WebKitGTK dev headers; verified only in GitHub Actions `rust-ci.yml`).

### Web (`rust/apps/web/`)
1. `npx tsc --noEmit` -> **PASS** (`TSC_EXIT=0`).
2. `npm test` (`vitest run`) -> **PASS** (`VITEST_EXIT=0`): **9 passed (9) test files, 40 passed (40) tests** in 7.55s.
3. `npm run build` (`tsc -b && vite build`) -> **PASS** (`BUILD_EXIT=0`):
   - `dist/index.html` `0.71 kB` (gzip `0.39 kB`)
   - `dist/assets/index-BpTy8z5i.css` `53.65 kB` (gzip `10.33 kB`)
   - `dist/assets/index-hRZyAkRH.js` `423.92 kB` (gzip `123.10 kB`)

### Legacy Root TS Workspace (`/home/antigravity/PratoolGit/KAAL_AGENT`)
- `ls node_modules` -> **does not exist**. Checks were **skipped** (did not run `npm install` at root during audit).

---

## 5. Repository Structure, Crates, Workflows & Schemas

### Workspace Crates (`rust/Cargo.toml`)
- **17 library crates:** `kaal-core`, `kaal-security`, `kaal-storage`, `kaal-ai`, `kaal-model-router`, `kaal-memory`, `kaal-tools`, `kaal-agent`, `kaal-voice`, `kaal-computer`, `kaal-browser`, `kaal-mcp`, `kaal-integrations`, `kaal-automation`, `kaal-sync`, `kaal-realtime`, `kaal-updater`
- **2 apps:** `rust/apps/api` (`kaal-api`), `rust/apps/desktop/src-tauri` (`kaal-desktop`)
- **Frontend:** `rust/apps/web` (`kaal-web@0.4.0`, React 19 + Vite 7 + TypeScript)
- **Tools:** `rust/tools/make-icons.py`, `rust/tools/mock-provider.py`

### CI/CD Workflows (`.github/workflows/`)

| Workflow | Triggers | Exact Behavior |
|---|---|---|
| `rust-ci.yml` | `push` to `main`; all `pull_request` | Matrix `ubuntu-latest` + `windows-latest`: installs Linux WebKitGTK deps on Ubuntu, builds `rust/apps/web`, runs `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. Separate `web` job runs `tsc --noEmit`, `npm run test`, `npm run build`. |
| `rust-windows-build.yml` | `push` to `[rust-rebuild, main]`, `tags: ['v*']`, `workflow_dispatch` (`permissions: contents: write`) | **No `paths:` filter!** Builds frontend, runs `cargo test --workspace`, builds NSIS `.exe`, MSI `.msi`, and `KAAL-Portable-x64.zip` (bundles `rust/README.md` and `rust/LICENSE`). **On every push to `main`**, auto-publishes/updates prerelease `v<version>-preview` (unsigned). **On `v*` tag**, publishes release (prerelease if tag contains `rc`). |
| `ci.yml` | `push` / `pull_request` to `main` | Legacy TS workspace: Node 24, `npm install`, setup script syntax checks, `smoke-pglite.mjs`, `npm run typecheck`, `npm test`, `npm run build`. |
| `windows-installer.yml` | `push` to `main` (legacy `paths:` filter only), `workflow_dispatch` | Legacy TS Tauri NSIS build with optional Authenticode signing (`WINDOWS_CERTIFICATE`, `WINDOWS_CERTIFICATE_PASSWORD`). Does **not** build `rust/`. |

### Database Schemas
- **Active SQLite schema:** `rust/crates/kaal-storage/migrations/0001_init.sql` (284 lines). Pragmas set in `rust/crates/kaal-storage/src/db.rs:31-34,54` (`WAL`, `foreign_keys(true)`, `busy_timeout(10s)`). Tables:
  - `app_settings`, `providers`, `models`, `conversations`, `messages` (+ `messages_fts` FTS5 + triggers), `memory_items` (+ `memory_fts` FTS5 + triggers), `tasks`, `task_steps`, `approvals` (stores `action_hash`), `tool_registry`, `mcp_servers`, `integrations`, `automation_jobs`, `automation_runs`, `execution_logs`, `permission_rules`, `sync_queue`, `schema_migrations`.
  - No secrets stored in SQLite by schema design (only `credential_key`).
- **Legacy PGlite/Postgres schema:** `services/api/migrations/001_initial.sql` through `005_database_dataset_grants.sql` (`users`, `workspaces`, `workspace_memberships`, `conversations`, `messages`, `memories` with `tsvector`, execution engine, Google OAuth, cloud connections, dataset grants).

### User Data Locations
- `rust/apps/api/src/state.rs:619-632` (`default_data_dir()`):
  - `KAAL_DATA_DIR` env override
  - Windows: `%APPDATA%\KAAL`
  - Unix: `$HOME/.local/share/kaal` (fallback `./kaal-data`)
- `rust/crates/kaal-core/src/paths.rs:17-62` (`AppPaths`): uses `directories::ProjectDirs::from("com", "KAAL", "KAAL")` (`data_dir`, `config_dir`, `cache_dir`, subdirs `attachments`, `logs`, `workspace`, `screenshots`).
- **Inconsistency:** `AppState` writes audit trail to `<data_dir>/audit/audit.jsonl` (`rust/apps/api/src/state.rs:218`), while `kaal-desktop` writes `desktop.log` to `<data_dir>/logs/desktop.log` (`rust/apps/desktop/src-tauri/src/lib.rs:158-162`) and `AppPaths::logs_dir()` returns `<data_dir>/logs` (`paths.rs:52`).
- Browser profile: `<data_dir>/browser-profile` (`state.rs:244`).
- Sync folder: `<data_dir>/sync` (`state.rs:264`).
- SQLite DB: `<data_dir>/kaal.db` (`state.rs:211`).
- Non-Windows credential vault: `<data_dir>/config/credentials.vault` + `<data_dir>/config/master.key` (`state.rs:192-193`, `credentials.rs:134,155`).

---

## 6. UI-to-Side-Effect Trace (13 Core Paths)

| # | Capability / Path | Evidence (`file:line`) | Status | Keep / Repair / Replace | Risk | Key Findings |
|---|---|---|---|---|---|---|
| 1 | **Chat & streaming** | `rust/apps/api/src/routes.rs:521-720`, `rust/crates/kaal-agent/src/chat.rs:29-155` | `VERIFIED` (mock provider e2e + 40 web tests); `IMPLEMENTED-UNVERIFIED` (live provider) | Keep | Low | `Ask` mode streams SSE deltas and persists user/assistant messages; `Execute`/`Plan`/`Autonomous` persist user + assistant/plan messages (fixed in `v0.4.0`). `run_turn` caps history to 40 messages (`chat.rs:60`). |
| 2 | **Model call & routing** | `rust/apps/api/src/state.rs:382-475`, `rust/crates/kaal-model-router/src/router.rs:16-220` | `IMPLEMENTED-UNVERIFIED` | Repair | **High** | `AppState::resolve_model` hardcodes `healthy: true` (`state.rs:398`), `TaskProfile::new(TaskKind::Chat, 1_000)` (`state.rs:454`), and `spent_today_usd: 0.0` (`state.rs:458`). Task-aware routing and daily budget caps are effectively bypassed. |
| 3 | **Tool execution & policy check** | `rust/crates/kaal-agent/src/lib.rs:311-468`, `rust/crates/kaal-tools/src/builtin.rs:260-316`, `rust/apps/api/src/state.rs:221` | `IMPLEMENTED-UNVERIFIED` | Repair | **High** | Policy evaluates `Verdict::{Allow, Ask, Deny}` and escalates `requires_approval`. **However:** (a) `state.rs:221` wires `MemoryClipboard::default()` instead of the real OS clipboard; (b) `builtin.rs:282` (`cmd`) lacks `CREATE_NO_WINDOW` and `kill_on_drop(true)` on timeout (`builtin.rs:296`); (c) `routes.rs:654` uses `AutoApprove` when `autonomy_level >= 3`. |
| 4 | **Approval creation & `decide_approval`** | `rust/crates/kaal-agent/src/lib.rs:350-412`, `rust/apps/api/src/routes.rs:2368-2388`, `rust/crates/kaal-storage/src/repos/tasks.rs:154-195` | `IMPLEMENTED-UNVERIFIED` (broken E2E) | **Repair (P0)** | **Critical** | `POST /api/approvals/{id}` (`routes.rs:2373-2388`) **only calls `state.db.decide_approval(id, status).await?`**. It **never resumes the suspended task, never executes the approved tool call, and never verifies `action_hash`** (`kaal_security::action_hash` is computed at `kaal-agent/src/lib.rs:360` and stored in SQLite, then unused). |
| 5 | **Task recovery & state machine** | `rust/crates/kaal-core/src/model.rs:383-427`, `rust/crates/kaal-storage/src/repos/tasks.rs:87-95`, `rust/crates/kaal-agent/src/lib.rs:246-586`, `rust/apps/api/src/routes.rs:667,893-930` | `IMPLEMENTED-UNVERIFIED` | **Repair (P0)** | **Critical** | `TaskStatus` has 8 variants (`Pending`, `Planning`, `AwaitingApproval`, `Running`, `Verifying`, `Completed`, `Failed`, `Cancelled`). **`unfinished_tasks()` (`tasks.rs:87`) is never called outside unit tests** — no crash/restart recovery exists. `routes.rs:667` passes a throwaway `CancellationToken::new()` so `POST /api/tasks/{id}/cancel` (`routes.rs:893`) only flips DB status and **cannot abort in-flight work**. Loop is bounded by `max_steps` (default 16) with retry only for `timed out`/`network`, **no duplicate-call / no-progress detector**. |
| 6 | **Memory** | `rust/crates/kaal-memory/src/lib.rs:81-260`, `rust/crates/kaal-storage/migrations/0001_init.sql:91-128` | `VERIFIED` (unit tests); `IMPLEMENTED-UNVERIFIED` (redaction gap) | Repair | **Medium-High** | 5-kind SQLite FTS5 memory with dedupe, conflict superseding, TTL expiry, edit/delete/export. **No `redact_secrets` call** before `remember()` / `extract()` stores content in SQLite & `memory_fts`. |
| 7 | **Voice** | `rust/crates/kaal-voice/src/local.rs:144-223`, `local_tts.rs:18,154,234`, `vad.rs:5-30`, `rust/apps/api/src/routes.rs:1988-2009` | `BLOCKED` (hardware); `IMPLEMENTED-UNVERIFIED` (local STT/TTS) | Repair | Medium | `local_tts.rs` (Piper/PowerShell SAPI) sets `CREATE_NO_WINDOW`, **but `local.rs:163` (`whisper.cpp`) does NOT**. `vad.rs` is RMS energy-based; no native WASAPI device enumeration exists in Rust (only existed in legacy TS `apps/desktop`). Audio hardware tests blocked on Linux VM. |
| 8 | **OAuth & credentials** | `rust/crates/kaal-security/src/credentials.rs:124-359`, `rust/apps/api/src/google_oauth/browser.rs:108-115`, `rust/apps/api/src/google_oauth/mod.rs:3-4,347-404` | `IMPLEMENTED-UNVERIFIED` (`FileCredentialStore` tested; Windows/Google live blocked) | Repair | **High** | `WindowsCredentialStore` uses `CRED_PERSIST_LOCAL_MACHINE` (`credentials.rs:308`) and `list_keys()` always returns `Ok(Vec::new())` (`credentials.rs:357`). `FileCredentialStore` stores plaintext base64 `master.key` beside `credentials.vault` (`credentials.rs:134,155`); `0o600` is `#[cfg(unix)]` only (`credentials.rs:202`). Google OAuth uses PKCE + loopback listener + `CREATE_NO_WINDOW` opener (`browser.rs:114`). |
| 9 | **MCP** | `rust/crates/kaal-mcp/src/lib.rs:127-263,410-416`, `rust/apps/api/src/state.rs:304-375` | `VERIFIED` (mock python stdio fixture); `IMPLEMENTED-UNVERIFIED` (real Windows servers) | Repair | Medium | Supports stdio & streamable HTTP (`text/event-stream`). Stdio `Command::new` (`lib.rs:135`) **lacks `CREATE_NO_WINDOW`** on Windows. Shutdown kills child (`lib.rs:413` + `kill_on_drop(true)`), no graceful JSON-RPC close. `state.rs:323` passes empty `headers` for HTTP MCP (does not pull `credential_key` from vault). No tool-schema drift detection/re-approval. |
| 10 | **Computer use** | `rust/crates/kaal-computer/src/windows.rs:42-395`, `rust/crates/kaal-computer/src/lib.rs:129-203`, `rust/apps/api/src/state.rs:234-241` | `BLOCKED` (Linux VM); `IMPLEMENTED-UNVERIFIED` (Windows) | Repair / Upgrade | **High** | `WindowsBackend` uses **GDI `BitBlt` primary monitor only** (`windows.rs:348-360`), not WGC and not multi-monitor virtual desktop. Sets `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` (`windows.rs:55`). `launch` omits `CREATE_NO_WINDOW` (`windows.rs:118`). **No global emergency stop hotkey.** `AppState` hardcodes `UnavailableOcr` (`state.rs:237`) even though `VisionOcr` exists in `kaal-computer/src/lib.rs:136`. |
| 11 | **Browser agent** | `rust/crates/kaal-browser/src/lib.rs:147-373,420-615`, `rust/apps/api/src/state.rs:243-247,366-375` | `IMPLEMENTED-UNVERIFIED` (mock CDP WebSocket test only) | Repair | **High** | Pure CDP over WebSocket (no Playwright); dedicated `--user-data-dir` (`lib.rs:190`); wraps page text in `fence_untrusted` (`lib.rs:499,526`). **Issues:** (a) hardcoded default `debug_port: 9222` (`lib.rs:160`) risks attaching to an unrelated Chrome on 9222; (b) `Command::new` omits `CREATE_NO_WINDOW` (`lib.rs:187`); (c) `AppState::shutdown()` (`state.rs:366-375`) **never calls `self.browser.close().await`**. |
| 12 | **Desktop shell (`kaal-desktop`)** | `rust/apps/desktop/src-tauri/src/lib.rs:1-171`, `Cargo.toml:1-27`, `tauri.conf.json:1-46`, `rust/apps/api/src/routes.rs:212-234` | `BLOCKED` (no WebKitGTK on VM; no Windows test) | Repair | **High** | **No single-instance plugin** despite doc comment (`lib.rs:2`). **No companion window.** **No native error screen** on bootstrap failure (`lib.rs:48-52` returns `Err` + writes `desktop.log`). Token passed in URL query string `/?token=...` (`lib.rs:74`). `authorize()` (`routes.rs:212-234`) has **no `Origin`/`Host` validation**. |
| 13 | **Audit log (`FileAuditLog`)** | `rust/crates/kaal-security/src/audit.rs:53-171` | `VERIFIED` (basic unit test); needs hardening | Repair | **High** | `detail` is redacted (`audit.rs:79,168`), **`target` is NOT redacted** (`audit.rs:77,166`). **No hash-chain / tamper evidence.** `recent()` calls `std::fs::read_to_string(&path)` (**unbounded full-file read**, `audit.rs:99`). No log rotation or retention policy. |

---

## 7. `Command::new` / `CREATE_NO_WINDOW` Audit Table

| File:Line | Binary / Call | `CREATE_NO_WINDOW` (`0x0800_0000`) | `kill_on_drop` | Risk / Action |
|---|---|---|---|---|
| `rust/crates/kaal-tools/src/builtin.rs:282` | `cmd /C ...` (Windows) | **MISSING** | **MISSING** | Flash console + orphan process on timeout -> add both |
| `rust/crates/kaal-tools/src/builtin.rs:288` | `sh -lc ...` (Unix) | N/A | **MISSING** | Orphan process on timeout -> add `kill_on_drop(true)` |
| `rust/crates/kaal-voice/src/local.rs:163` | `whisper.cpp` binary | **MISSING** | YES (`:176`) | Flash console on Windows -> add `creation_flags` |
| `rust/crates/kaal-voice/src/local_tts.rs:143` | Piper TTS binary | YES (`:154`) | Check | OK for console suppression |
| `rust/crates/kaal-voice/src/local_tts.rs:225` | `powershell.exe` (SAPI) | YES (`:234`) | Check | OK for console suppression |
| `rust/crates/kaal-mcp/src/lib.rs:135` | MCP stdio `command` | **MISSING** | YES (`:142`) | Flash console on Windows -> add `creation_flags` |
| `rust/crates/kaal-computer/src/windows.rs:118` | `launch(&target)` | **MISSING** | N/A (detached GUI app) | Document intentional behavior for GUI vs CLI targets |
| `rust/crates/kaal-browser/src/lib.rs:187` | Chrome/Edge CDP spawn | **MISSING** | Manual `Drop::close` | Add `CREATE_NO_WINDOW` when headless; call `browser.close()` in `AppState::shutdown` |
| `rust/apps/api/src/google_oauth/browser.rs:108` | `cmd /C start` / `open` / `xdg-open` | YES (`:114`) | N/A | OK |

---

## 8. Stubs, Mocks, Hardcoded Behavior & Fake Status Scan

- Production code scanned cleanly for `TODO`/`FIXME`/`unimplemented!` (only `unimplemented!` found is in test helper `rust/crates/kaal-tools/src/builtin.rs:677`; mocks/stubs are confined to unit/integration tests and `rust/tools/mock-provider.py`).
- **Real production stubs / gaps masquerading as wired features:**
  1. `rust/apps/api/src/state.rs:221` — `MemoryClipboard::default()` wired into real desktop `ToolContext`.
  2. `rust/apps/api/src/state.rs:237` — `UnavailableOcr` hardcoded in real desktop `ComputerService` despite `VisionOcr` existing.
  3. `rust/apps/api/src/state.rs:398,454,458` — `resolve_model` hardcodes `healthy: true`, `TaskKind::Chat`, `prompt_tokens: 1_000`, `spent_today_usd: 0.0`.
  4. `rust/apps/api/src/routes.rs:2373-2388` — `decide_approval` updates SQLite only; never resumes task or checks `action_hash`.
  5. `rust/apps/api/src/routes.rs:667` — throwaway `CancellationToken::new()` makes live task cancellation a no-op on the running task.
  6. `rust/crates/kaal-security/src/credentials.rs:357` — `WindowsCredentialStore::list_keys()` always returns `Ok(Vec::new())`.
- **Frontend (`rust/apps/web/src/`):** No `TODO`/`FIXME`/`coming soon`/`not implemented` or fake hardcoded `Connected` badges found in production views (all `Connected` hits are label maps/stat headers/section titles).
- **Secret redaction regex gap:** `rust/crates/kaal-core/src/text.rs:6-14` covers `sk-/pk-/rk-`, `Bearer`, `AKIA`, `gh[pousr]_`, `xox[baprs]-`, JSON/kv keys, and JWTs — does not yet explicitly cover Google `AIza...` / `ya29...` tokens.

---

## 9. License & Repository Metadata Audit

### Workspace Discrepancies (ESCALATED TO OWNER — NOT MODIFIED)

| File | Declared Value | Discrepancy |
|---|---|---|
| `LICENSE` (root) | **MIT License**, `Copyright (c) 2026 PratoolGit` | Conflicts with `rust/Cargo.toml` |
| `rust/LICENSE` | **MIT License**, `Copyright (c) 2026 PratoolGit` | Conflicts with `rust/Cargo.toml`; bundled into `KAAL-Portable-x64.zip` by `rust-windows-build.yml` |
| `rust/Cargo.toml` (`[workspace.package]`) | `license = "Apache-2.0"` | Conflicts with both `LICENSE` files (`MIT`) |
| `rust/Cargo.toml` (`[workspace.package]`) | `repository = "https://github.com/PratoolGit/KAAL"` | Missing `_AGENT` suffix; actual repo is `https://github.com/PratoolGit/KAAL_AGENT` |

All 19 Rust workspace packages inherit both `Apache-2.0` and `https://github.com/PratoolGit/KAAL` via `license.workspace = true` / `repository.workspace = true`.

### Third-Party Rust Crate Licenses (`cargo metadata`)
Permissive (`MIT`, `Apache-2.0`, `BSD-*`, `ISC`, `Unlicense`) except for these notable entries:
- **`MPL-2.0` (weak file-level copyleft):** `cssparser 0.38.0`, `cssparser-macros 0.7.1`, `dtoa-short 0.3.5`, `option-ext 0.2.0`, `selectors 0.41.0`.
- **Tri-licensed with optional `LGPL-2.1-or-later`:** `r-efi 5.3.0`, `r-efi 7.2.0` (`MIT OR Apache-2.0 OR LGPL-2.1-or-later` — compliant under MIT/Apache-2.0).
- **Dual `Unlicense OR MIT` / `Unlicense/MIT`:** `aho-corasick`, `byteorder`, `byteorder-lite`, `memchr`, `same-file`, `walkdir`, `winapi-util`.
- No `GPL`/`AGPL`/`SSPL`/`BUSL` crates detected.
