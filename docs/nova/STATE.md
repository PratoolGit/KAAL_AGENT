# KAAL NOVA — Project State

- **Last updated:** 2026-12-29
- **Current milestone:** **Wave 4 — Docs/State sync (Waves 1–3 & Blood Gate 1 verified locally; awaiting push & Windows/hardware gates)**
- **Last good SHA:** `7e618e3b71522320fa699736137d7a4c7f64f846` (Waves 1–3 verified locally; `origin/main` pushed through `3a9b7679b54b774669290ce6ce634807e253429f`)
- **Baseline tag:** `pre-nova-baseline` -> `f703b44557adbe2de28e1dd56d10b0fa5e0b4d2d` (pushed to `origin`)
- **Branch:** `main` (single-writer serial handoff; Wave 4 docs commit not pushed)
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

---

## Latest Reproduced Automated Test Totals

- **Rust** (`cargo test --workspace --exclude kaal-desktop`): **399 passed, 0 failed, 0 ignored across 45 suites** (`cargo fmt --all -- --check` and `cargo clippy --workspace --exclude kaal-desktop --all-targets -- -D warnings` clean; pre-existing manifest warning: unused dependency `kaal-ai` in `kaal-updater`).
- **Web** (`rust/apps/web`): **`tsc --noEmit` 0 errors, Vitest 10/10 files, 48/48 passed, `vite build` clean** (`433.73 kB` JS / `54.24 kB` CSS).
- **Combined total:** **447 automated tests passing**.
- **VM browser tooling note:** `/usr/bin/google-chrome` (`Google Chrome 158.0.8127.36`) is installed on this VM; live CDP E2E has **not** yet been run (`IMPLEMENTED-UNVERIFIED`).

---

## Capability Status Snapshot

Strictly four statuses: `VERIFIED`, `IMPLEMENTED-UNVERIFIED`, `BLOCKED`, `NOT STARTED`.

| Capability | Status | Evidence / Reason |
|---|---|---|
| Rust workspace checks (`--exclude kaal-desktop`) | `VERIFIED` | `fmt --check` clean, `clippy -D warnings` clean (1 pre-existing manifest warning: unused `kaal-ai` in `kaal-updater`), **399/399** tests across 45 suites |
| Web frontend (`rust/apps/web`) | `VERIFIED` | `tsc --noEmit` 0 errors, Vitest **10/10 files (48/48)**, `vite build` clean (`433.73 kB` JS / `54.24 kB` CSS) |
| Safety Kernel (redaction, hash-chain audit, approval binding, `Deny` check, IPv6 `strip_port`, emergency stop, live cancel, crash recovery) | `VERIFIED` | `3a9b767` passed VERIFY + `KAAL CI` (33s) + `Rust CI` Ubuntu+Windows (4m55s); open follow-ups: >1 MiB single trailing line guard, `sync_data()`, mandatory `actionHash`, SQL CAS guard on `decide_approval` |
| UI API contracts & Emergency Stop (`POST /api/stop`, `actionHash`, `Computer.tsx`, `routingMode`) | `VERIFIED` | `fad4297` passed VERIFY (48/48 web tests including `Wave2c.test.tsx`); `Ctrl/Cmd+Shift+Escape`, topbar, Command Palette wired |
| Chat & streaming (`Ask` + persistence + backend cancel) | `VERIFIED` | Mock E2E & frontend tests pass (`fad4297` wires `Chat` stop to backend cancel); live external LLM provider call is `IMPLEMENTED-UNVERIFIED` |
| Model routing, dual-brain & daily budget enforcement | `IMPLEMENTED-UNVERIFIED` | UI sends `routingMode` (`economy`/`quality`); System 1 / System 2 dual-brain router, real `healthy`/`TaskKind`/budget enforcement still open |
| Tool policy check & built-in tools | `VERIFIED` (hygiene) / `IMPLEMENTED-UNVERIFIED` (OS) | `0fe703d` adds `CREATE_NO_WINDOW` in `builtin.rs` & `kill_on_drop(true)` on `cmd`/`sh`; real OS clipboard replacement & `AppLaunch`/`InputControl` arg policy matching still open |
| No-progress detector (3 turns), budgets, `Paused`/`Queued`/`NeedsReview`, routine approval | `NOT STARTED` | Bounded by `max_steps` only; state-machine extensions remain open in `kaal-agent` |
| Memory FTS5 + secret redaction on ingest & `extract()` PEM ordering | `VERIFIED` | `b20e8ca` + `3a9b767` verified in `Rust CI` (Ubuntu+Windows) |
| Audit log (`FileAuditLog` hash chain & `target` redaction) | `VERIFIED` | Hash chain & redaction verified in `3a9b767`; >1 MiB single trailing line guard & `sync_data()` still open |
| Credentials (`FileCredentialStore`) | `VERIFIED` | Unit-tested AES-256-GCM vault (`0o600` Unix-only for `master.key`) |
| Credentials (`WindowsCredentialStore`) | `BLOCKED` | Windows-only runtime; `list_keys()` returns empty vec (`credentials.rs:357`) |
| Google OAuth loopback PKCE | `IMPLEMENTED-UNVERIFIED` | Mock HTTP transport tests pass; live browser sign-in requires owner |
| MCP client (stdio + HTTP, auth, fencing, tool hash) | `VERIFIED` (mock) / `IMPLEMENTED-UNVERIFIED` (real) | `0fe703d` adds `SecretString` auth forwarding (`send_http` + `notify`), canonical `tool_definition_hash`, `fence_tool_output` `mcp:<server>:<tool>`, `CREATE_NO_WINDOW` |
| Integrations (`database.rs` TLS & `whatsapp.rs` `verify_token`) | `IMPLEMENTED-UNVERIFIED` | TLS enforcement in `kaal-integrations/src/database.rs` & constant-time `verify_token` in `whatsapp.rs` still open |
| Computer use core (`compact.rs`, `motion.rs`, arg forwarding, `CREATE_NO_WINDOW`) | `VERIFIED` (unit) / `BLOCKED` (Windows runtime) | `93d0622` verified; Windows UIA/WGC, built-in OCR, `ClipboardTool::invoke` bypass fix, `PermissionPolicy::evaluate_tool` arg matching, global stop hotkey, physical input pause & 6×10 Windows runs remain open/`BLOCKED` |
| Browser agent (`kaal-browser` CDP, ephemeral port, `ChildGuard`, URL guard, fencing) | `IMPLEMENTED-UNVERIFIED` | `6ce1473` verified on unit + injection fixture tests; Chrome `158.0.8127.36` is installed on VM but live CDP E2E has not yet been run |
| Voice (`local.rs` hygiene, `session.rs` mute/barge-in, `VOICE_HARDWARE_TEST.md`) | `VERIFIED` (unit) / `BLOCKED` (hardware) | `7e618e3` verified; native WASAPI/`cpal`, Silero VAD, streaming STT/TTS, pinned model downloader/checksums, AEC, `local_tts.rs` `.kill_on_drop(true)`, API/UI `VoiceSession` wiring & hardware test execution remain open/`BLOCKED` |
| Desktop shell (`kaal-desktop`) | `BLOCKED` (VM) / `IMPLEMENTED-UNVERIFIED` | Builds on `windows-latest` CI (`Rust CI` passed on `3a9b767`); missing single-instance plugin, floating companion window, bootstrap error screen, token query-string replacement |
| `BLOOD` Gate 1 (`anomalyco/blood` `v0.0.26`, Linux x86-64) | `VERIFIED` | Empirical spike recorded in [BLOOD_ASSESSMENT.md](BLOOD_ASSESSMENT.md): **CONDITIONAL GO** for Gate 2 |
| `BLOOD` Gate 2 (optional pure leaf crate + Windows ABI proof) | `NOT STARTED` / `BLOCKED` (Windows ABI) | Requires default-OFF Cargo feature flag, pure-Rust fallback, differential tests, and `tools/verify/windows-abi/run_proof_windows.ps1` on Windows |
| Release readiness (Section 15: signing, SBOM, 2-build diff, 8h soak, clean Win11 install/upgrade, owner approval) | `BLOCKED` / `NOT STARTED` | Signing secrets, Windows 11 hardware soak, SBOM, 2-build diff, and owner approval pending |
| Legacy root TS workspace checks | `BLOCKED` | Root `node_modules` not installed on VM (frozen legacy codebase) |

---

## Remaining Open Gaps & Blockers

1. **Owner license & repository metadata decision:** Root `LICENSE` and `rust/LICENSE` declare `MIT`, while `rust/Cargo.toml` sets `license = "Apache-2.0"` and `repository = "https://github.com/PratoolGit/KAAL"` (missing `_AGENT`). Do not modify until owner confirms.
2. **Integrations security:** `kaal-integrations/src/database.rs` TLS enforcement and `whatsapp.rs` constant-time `verify_token`.
3. **`kaal-computer` open items:**
   - `ClipboardTool::invoke` still bypasses `ComputerService::run`.
   - `PermissionPolicy::evaluate_tool` arg matching for `AppLaunch` / `InputControl`.
   - WGC capture, Windows built-in OCR, global stop hotkey, physical input pause, and 6×10 Windows acceptance runs.
4. **`kaal-voice` open items:**
   - Native WASAPI / `cpal`, Silero VAD, true streaming STT/TTS, pinned model downloader/checksums, AEC.
   - `local_tts.rs` `.kill_on_drop(true)`.
   - Wiring `VoiceSession` into API/UI and executing `docs/nova/VOICE_HARDWARE_TEST.md` on hardware.
5. **`kaal-desktop` open items:** Single-instance plugin, floating companion window, bootstrap error screen, token query-string replacement.
6. **`kaal-agent` open items:** System 1 / System 2 dual-brain router, no-progress detector (3 turns), time/cost budget enforcement, `Paused` / `Queued` / `NeedsReview` states, routine approval.
7. **`kaal-security` / `audit.rs` / `routes.rs` follow-ups:** >1 MiB single trailing line guard, `sync_data()`, making `actionHash` mandatory now that UI sends it, and SQL CAS guard on `decide_approval`.
8. **Live browser CDP E2E:** `/usr/bin/google-chrome` (`158.0.8127.36`) is installed on this VM; live CDP E2E remains unexecuted (`IMPLEMENTED-UNVERIFIED`).
9. **Blood Gate 2 & Windows ABI:** Optional pure leaf crate behind a default-OFF feature flag + pure-Rust fallback + differential tests + Windows ABI proof (`tools/verify/windows-abi/run_proof_windows.ps1`).
10. **Section 15 release items & VM limits:** Authenticode signing secrets, SBOM, 2-build diff, 8h soak, clean Windows 11 install/upgrade, owner release approval, and Windows hardware gates (EXE/UIA/WGC/DPI/WASAPI).
11. **CI auto-preview trigger:** `rust-windows-build.yml` has no `paths:` filter and updates `v0.4.0-preview` on every push to `main`.

---

## Next Action

Review and push local verified commits (`0fe703d`..`7e618e3` + this Wave 4 docs commit) to `origin/main` so `Rust CI` runs on Ubuntu + Windows for Waves 2b–3c, run live CDP E2E against installed Chrome `158.0.8127.36`, resolve owner decision on `MIT` vs `Apache-2.0` + `repository` URL, and prioritize remaining security/agent/desktop/computer/voice follow-ups and optional Blood Gate 2.
