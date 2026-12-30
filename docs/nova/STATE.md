# KAAL NOVA — Project State

- **Last updated:** 2026-12-30
- **Current milestone:** **Wave 6 complete locally (Waves 1–6, live Chrome CDP E2E & Blood Gate 2 Linux leaf verified locally; awaiting push & Windows/hardware gates)**
- **Last good SHA:** `9ab748ee3ad2d41218f7ae888bf4e927812d221b` (Waves 1–6 verified locally; `origin/main` pushed through `3a9b7679b54b774669290ce6ce634807e253429f`)
- **Baseline tag:** `pre-nova-baseline` -> `f703b44557adbe2de28e1dd56d10b0fa5e0b4d2d` (pushed to `origin`)
- **Branch:** `main` (single-writer serial handoff; Wave 4–6 commits not pushed)
- **Spec note:** The Master Execution Prompt was supplied in chat and is not yet committed to `docs/nova/MASTER_PROMPT.md` on disk (not a blocking missing spec).

---

## Verified Commit Ledger (`main`)

| Commit SHA | Scope | VERIFY Result | Push / CI Status |
|---|---|---|---|
| `f703b44557adbe2de28e1dd56d10b0fa5e0b4d2d` | Baseline `v0.4.0` (`pre-nova-baseline` tag) | Baseline | Pushed to `origin` |
| `bdf2bb70528ee7f1967558114c758f6dbda15cc8` | M0 Phase 0 docs (`AUDIT.md`, `PLAN.md`, `DECISIONS.md`, `STATE.md`) | **PASS** | Pushed |
| `b20e8ca30a90f01fe6dc9e248a025c8e3574279d` | M2 Safety Kernel (secret redaction, hash-chain audit, policy regex cache, memory redaction, emergency stop, live cancel, crash recovery, approval binding, browser shutdown) | **FAIL** (found `Deny` bypass & IPv6 `strip_port` bypass) | Superseded by `3a9b767` |
| `3a9b7679b54b774669290ce6ce634807e253429f` | M2 Safety Kernel fix (`Deny`-policy check in `decide_approval`, hardened `strip_port`, terminal task guard, `settle_linked_task_and_step`, `extract()` PEM ordering, +4 regression tests) | **PASS** | Pushed to `origin/main`; `KAAL CI` PASS (`33s`), `Rust CI` Ubuntu+Windows PASS (`4m55s`) |
| `0fe703db5dde3b0a5862c628f812d0e611696560` | Wave 2b `INTEG` (MCP `SecretString` auth header forwarding on `send_http` + `notify`, canonical `tool_definition_hash`, `fence_tool_output` `mcp:<server>:<tool>`, `CREATE_NO_WINDOW` in `builtin.rs` & `kaal-mcp/src/lib.rs`, `kill_on_drop(true)` on `cmd`/`sh`) | **PASS** | Local `main` (unpushed) |
| `fad429729773904ac51cd01e982f1da14d2066a6` | Wave 2c `UI` (`routingMode` `economy`/`quality`, `Tasks` `step.result`/`succeeded`/`verifying`, `Activity` outcomes, `actionHash` on all 8 `decideApproval` calls, Emergency Stop `POST /api/stop` in topbar + Command Palette + `Ctrl/Cmd+Shift+Escape`, `Chat` stop backend cancel, `Agents` all 12 `PermissionCategory` values, `Live` camelCase `VoiceCapabilities`, new honest `Computer.tsx` view) | **PASS** (48/48 web tests, `tsc --noEmit`, `vite build` 433.73 kB JS / 54.24 kB CSS) | Local `main` (unpushed) |
| `93d0622f89b711450acf23f9e50f116350dfc5cd` | Wave 3a `COMPUTER` (`compact.rs` stable short IDs/keys/diff, `motion.rs` 96×54 BT.601 luma `SettleDetector`, real JSON args forwarded across all 10 `ComputerService::run` call sites, `windows.rs` `CREATE_NO_WINDOW`) | **PASS** | Local `main` (unpushed) |
| `6ce1473d16a0182fab826389ef249ab8c2867f55` | Wave 3b `BROWSER` (ephemeral debug port `0` + `allocate_loopback_port()`, RAII `ChildGuard`, `#[cfg(windows)] CREATE_NO_WINDOW` headless, `validate_url`, tag-breakout-safe `fence_page_snapshot`, `is_consequential_action`, malicious injection fixture test) | **PASS** | Local `main` (unpushed) |
| `7e618e3b71522320fa699736137d7a4c7f64f846` | Wave 3c `VOICE` (`local.rs` `CREATE_NO_WINDOW` + `kill_on_drop`, `session.rs` `muted` suppression & `turn_id` barge-in invalidation + 5 tests, `docs/nova/VOICE_HARDWARE_TEST.md`) | **PASS** | Local `main` (unpushed) |
| `2599a32d2c1ea02d76c28a44fe62af693068ea7a` | Wave 4 `DOCS` (recorded BLOOD Gate 1 assessment and synced `STATE.md`/`DECISIONS.md` for Waves 1–3) | **PASS** | Local `main` (unpushed) |
| `43c691ae27b7fc7a21a568eabc85e26e6a281767` | Wave 5 (`feat(nova): Wave 5 — dual-brain System 1/progress/steering, semantic waits, CDP fix + Chrome E2E, security & DB TLS`): `kaal-agent` (`system1.rs`, `progress.rs`, `steering.rs`, `max_duration`, `tests/nova_agent.rs` 34/34); `kaal-computer` (`wait.rs` semantic waits + PNG-backed `wait_until_settled` + multi-monitor negative-coord DPI helpers, `ClipboardTool` routed through `ComputerService::run` without leaking clipboard secrets, 30/30); `kaal-browser` (fixed CDP target bug `/json/version` -> `/json/list` page target + propagate `Page.enable`/`Runtime.enable`, `tests/chrome_e2e.rs` passing against live **Google Chrome 158.0.8127.36**, 7/7 unit + 1/1 live E2E, zero orphan processes); `kaal-security` / `kaal-integrations` / `kaal-voice` (arg-scoped policy for `AppLaunch`, `InputControl`, `Browser`; >1 MiB audit tail guard + `sync_data()`; `database.rs` remote TLS enforcement; `whatsapp.rs` constant-time `verify_token`; `local_tts.rs` `.kill_on_drop(true)`) | **PASS** | Local `main` (unpushed) |
| `9ab748ee3ad2d41218f7ae888bf4e927812d221b` | Wave 6 (`feat(nova): Wave 6 — steering/system1/browser APIs, Browser UI & Floating Companion, desktop lockfile/tray stop, Blood Gate 2 leaf`): `kaal-api` (`POST /api/system1/route`, `GET /api/agent/status`, `POST /api/agent/{steer,pause,resume,takeover}`, `GET /api/browser/status`, `POST /api/browser/{open,close}`, steering wired into `AgentRuntime`, `tests/nova_api.rs` 4/4, `safety_kernel` 9/9); `rust/apps/web` (new `views/Browser.tsx` with untrusted badge + real `/api/browser/*`, new draggable `components/CompanionOverlay.tsx` with live state + Pause/Resume/Take Over/Stop + steering input, `Wave6.test.tsx`); `kaal-desktop` (single-instance PID lockfile guard `kaal.lock` with stale-PID recovery, Windows startup error `MessageBox` with `CREATE_NO_WINDOW`, tray `Emergency Stop` menu item, +3 unit tests); `rust/blood/kaal_leaf/` (standalone Gate 2 pure Blood leaf package: `kaal_leaf_system1_classify` + `kaal_leaf_secret_scan`, `BLOOD_CPU=x86-64` `.so` = `111 KB` kept out of git, `blood check` ok, `blood test` 4/4, differential parity 54/54 vectors with 0 mismatches/traps) | **PASS** (Rust 436/436, Web 51/51, Blood 4/4; `kaal-desktop` `IMPLEMENTED-UNVERIFIED` pending Windows CI) | Local `main` (unpushed) |

---

## Latest Reproduced Automated Test Totals

- **Rust** (`cargo test --workspace --exclude kaal-desktop`): **436 passed, 0 failed, 0 ignored across 48 suites** (`cargo fmt --all -- --check` and `cargo clippy --workspace --exclude kaal-desktop --all-targets -- -D warnings` clean; pre-existing manifest warning: unused dependency `kaal-ai` in `kaal-updater`). Key Wave 5/6 suites: `kaal-agent` `tests/nova_agent.rs` (`34/34`), `kaal-computer` (`30/30`), `kaal-browser` (`7/7` unit + `1/1` live Chrome E2E), `kaal-api` `tests/nova_api.rs` (`4/4`) + `safety_kernel` (`9/9`).
- **Web** (`rust/apps/web`): **`tsc --noEmit` 0 errors, Vitest 11/11 files, 51/51 passed, `vite build` clean** (`445.66 kB` JS / `56.49 kB` CSS).
- **Blood** (`rust/blood/kaal_leaf/`): **`blood check` ok, `blood test` 4/4 passed**, differential parity **54/54 vectors (0 mismatches, 0 traps)**, `BLOOD_CPU=x86-64` `.so` = `111 KB` (kept out of git).
- **Combined total:** **491 automated tests passing** (`436` Rust + `51` Web + `4` Blood).
- **VM browser tooling note:** `/usr/bin/google-chrome` (`Google Chrome 158.0.8127.36`) is installed on this VM; `kaal-browser` `tests/chrome_e2e.rs` passed `1/1` live CDP E2E with zero orphan processes.

---

## Capability Status Snapshot

Strictly four statuses: `VERIFIED`, `IMPLEMENTED-UNVERIFIED`, `BLOCKED`, `NOT STARTED`.

| Capability | Status | Evidence / Reason |
|---|---|---|
| Rust workspace checks (`--exclude kaal-desktop`) | `VERIFIED` | `fmt --check` clean, `clippy -D warnings` clean (1 pre-existing manifest warning: unused `kaal-ai` in `kaal-updater`), **436/436** tests across 48 suites |
| Web frontend (`rust/apps/web`) | `VERIFIED` | `tsc --noEmit` 0 errors, Vitest **11/11 files (51/51)**, `vite build` clean (`445.66 kB` JS / `56.49 kB` CSS); includes `Browser.tsx`, `CompanionOverlay.tsx`, `Wave6.test.tsx` |
| Safety Kernel (redaction, hash-chain audit, approval binding, `Deny` check, IPv6 `strip_port`, emergency stop, live cancel, crash recovery, arg-scoped policy) | `VERIFIED` | `3a9b767` passed `KAAL CI` + `Rust CI`; `43c691a` adds arg-scoped policy (`AppLaunch`, `InputControl`, `Browser`) & >1 MiB audit tail guard + `sync_data()`; `9ab748e` passes `safety_kernel` (`9/9`) |
| UI API contracts & Emergency Stop (`POST /api/stop`, `actionHash`, `Computer.tsx`, `Browser.tsx`, `CompanionOverlay.tsx`, `routingMode`) | `VERIFIED` | `fad4297` + `9ab748e` verified (51/51 web tests including `Wave2c.test.tsx` & `Wave6.test.tsx`); `Ctrl/Cmd+Shift+Escape`, topbar, Command Palette & companion overlay wired |
| Agent control/steering APIs (`POST /api/system1/route`, `GET /api/agent/status`, `POST /api/agent/{steer,pause,resume,takeover}`, `GET/POST /api/browser/*`) | `VERIFIED` | `9ab748e` wires steering into `AgentRuntime`; `kaal-api` `tests/nova_api.rs` (`4/4`) passed |
| Dual-brain System 1 router, 3-turn no-progress detector, steering & `max_duration` (`kaal-agent`) | `VERIFIED` | `43c691a` adds `system1.rs`, `progress.rs`, `steering.rs`, `max_duration`; `tests/nova_agent.rs` (`34/34`) passed |
| Chat & streaming (`Ask` + persistence + backend cancel) | `VERIFIED` | Mock E2E & frontend tests pass (`fad4297` wires `Chat` stop to backend cancel); live external LLM provider call is `IMPLEMENTED-UNVERIFIED` |
| Tool policy check & built-in tools | `VERIFIED` (unit/hygiene) / `IMPLEMENTED-UNVERIFIED` (OS) | `0fe703d` adds `CREATE_NO_WINDOW` & `kill_on_drop(true)`; `43c691a` adds arg-scoped policy (`AppLaunch`, `InputControl`, `Browser`) & routes `ClipboardTool` through `ComputerService::run` without leaking clipboard secrets |
| Memory FTS5 + secret redaction on ingest & `extract()` PEM ordering | `VERIFIED` | `b20e8ca` + `3a9b767` verified in `Rust CI` (Ubuntu+Windows) |
| Audit log (`FileAuditLog` hash chain, `target` redaction, >1 MiB tail guard & `sync_data()`) | `VERIFIED` | Hash chain & redaction verified in `3a9b767`; >1 MiB audit tail guard + `sync_data()` added & verified in `43c691a` |
| Credentials (`FileCredentialStore`) | `VERIFIED` | Unit-tested AES-256-GCM vault (`0o600` Unix-only for `master.key`) |
| Credentials (`WindowsCredentialStore`) | `BLOCKED` | Windows-only runtime; `list_keys()` returns empty vec (`credentials.rs:357`) |
| Google OAuth loopback PKCE | `IMPLEMENTED-UNVERIFIED` | Mock HTTP transport tests pass; live browser sign-in requires owner |
| MCP client (stdio + HTTP, auth, fencing, tool hash) | `VERIFIED` (mock) / `IMPLEMENTED-UNVERIFIED` (real) | `0fe703d` adds `SecretString` auth forwarding (`send_http` + `notify`), canonical `tool_definition_hash`, `fence_tool_output` `mcp:<server>:<tool>`, `CREATE_NO_WINDOW` |
| Integrations (`database.rs` remote TLS enforcement & `whatsapp.rs` constant-time `verify_token`) | `VERIFIED` (unit) / `BLOCKED` (live accounts) | `43c691a` implements remote TLS enforcement in `database.rs` & constant-time `verify_token` in `whatsapp.rs`; live WhatsApp/MongoDB/cloud accounts require owner |
| Computer use core (`compact.rs`, `motion.rs`, `wait.rs`, `ClipboardTool` redaction, arg forwarding, `CREATE_NO_WINDOW`) | `VERIFIED` (unit) / `BLOCKED` (Windows runtime) | `93d0622` + `43c691a` (`30/30` passed, includes PNG-backed `wait_until_settled` & multi-monitor negative-coord DPI helpers); Windows UIA/WGC, Windows OCR, global stop hotkey, physical input pause & 6×10 Windows runs remain `BLOCKED` |
| Browser agent (core/headless Chrome CDP, `/json/list` target fix, ephemeral port, `ChildGuard`, URL guard, fencing) | `VERIFIED` | `6ce1473` + `43c691a` (fixed `/json/version` -> `/json/list` page target + propagate `Page.enable`/`Runtime.enable`); `7/7` unit + `1/1` live E2E against **Google Chrome 158.0.8127.36** with zero orphan processes |
| Voice (`local.rs`/`local_tts.rs` hygiene, `session.rs` mute/barge-in, `VOICE_HARDWARE_TEST.md`) | `VERIFIED` (unit) / `BLOCKED` (hardware) | `7e618e3` + `43c691a` (`local_tts.rs` `.kill_on_drop(true)`); physical voice hardware (`VOICE_HARDWARE_TEST.md`, native WASAPI/`cpal`/Silero/AEC/streaming STT/TTS) remains `BLOCKED` |
| Desktop shell (`kaal-desktop`: PID lockfile `kaal.lock`, Windows `MessageBox` startup error, tray `Emergency Stop`) | `IMPLEMENTED-UNVERIFIED` | `9ab748e` adds `kaal.lock` with stale-PID recovery, Windows startup error `MessageBox` (`CREATE_NO_WINDOW`), tray `Emergency Stop` & +3 unit tests; awaiting `Rust CI` Ubuntu+Windows run on push |
| `BLOOD` Gate 1 (`anomalyco/blood` `v0.0.26`, Linux x86-64) | `VERIFIED` | Empirical spike recorded in [BLOOD_ASSESSMENT.md](BLOOD_ASSESSMENT.md): **CONDITIONAL GO** for Gate 2 |
| `BLOOD` Gate 2 (Linux pure leaf `rust/blood/kaal_leaf/`) | `VERIFIED` | `9ab748e`: `kaal_leaf_system1_classify` + `kaal_leaf_secret_scan`, `BLOOD_CPU=x86-64` `.so` = `111 KB` (out of git), `blood check` ok, `blood test` **4/4**, differential parity **54/54 vectors (0 mismatches, 0 traps)** |
| `BLOOD` Gate 2 (Windows DLL ABI proof) | `BLOCKED` | Requires `tools/verify/windows-abi/run_proof_windows.ps1` on Windows hardware/CI |
| Release readiness (Section 15: Authenticode signing, SBOM, 2-build diff, 8h soak, clean Win11 install/upgrade, owner approval) | `BLOCKED` | Signing secrets, clean Windows 11 install/upgrade, 8h soak, SBOM, 2-build diff, and owner approval pending |
| Legacy root TS workspace checks | `BLOCKED` | Root `node_modules` not installed on VM (frozen legacy codebase) |

---

## Remaining Open Gaps & Blockers

1. **Owner license & repository metadata decision:** Root `LICENSE` and `rust/LICENSE` declare `MIT`, while `rust/Cargo.toml` sets `license = "Apache-2.0"` and `repository = "https://github.com/PratoolGit/KAAL"` (missing `_AGENT`). Do not modify until owner confirms.
2. **Windows hardware acceptance (`kaal-computer`):** 6×10 runs (calculator, notepad, downloads, multi-monitor, dialog, stop), WGC capture, Windows built-in OCR, global stop hotkey, and physical input pause.
3. **Physical voice hardware (`kaal-voice`):** Native WASAPI / `cpal`, Silero VAD, true streaming STT/TTS, pinned model downloader/checksums, AEC, and executing `docs/nova/VOICE_HARDWARE_TEST.md` on hardware.
4. **Live external accounts & providers:** Live Google OAuth browser sign-in, live external LLM provider call, live WhatsApp, live MongoDB, and live cloud accounts require owner credentials/environment.
5. **`kaal-desktop` CI verification:** Run `Rust CI` Ubuntu+Windows after push to verify Wave 6 (`kaal.lock`, Windows `MessageBox`, tray `Emergency Stop`). Remaining desktop polish: token query-string replacement.
6. **Blood Windows DLL ABI proof:** Execute `tools/verify/windows-abi/run_proof_windows.ps1` on Windows to prove DLL ABI parity beyond the verified Linux x86-64 `.so` (`111 KB`).
7. **Section 15 release items:** Authenticode signing, clean Windows 11 install/upgrade, 8h soak, SBOM, 2-build diff, and owner release approval.
8. **CI auto-preview trigger:** `rust-windows-build.yml` has no `paths:` filter and updates `v0.4.0-preview` on every push to `main`.

---

## Next Action

Review and push local verified commits (`0fe703d`..Wave 6 docs commit) to `origin/main` so `Rust CI` runs on Ubuntu + Windows for Waves 2b–6 (including `kaal-desktop`), resolve owner decision on `MIT` vs `Apache-2.0` + `repository` URL, and execute Windows hardware gates (6×10 computer use, voice hardware script, Blood Windows DLL ABI proof, clean Win11 install/upgrade, Authenticode signing, and 8h soak).
