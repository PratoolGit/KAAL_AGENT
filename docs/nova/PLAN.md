# KAAL NOVA — Execution Plan (M0–M10)

Adapted honestly to the **three-tier verification environment**:
1. **Linux devbox (this VM):** Rust core/API/tests (`--exclude kaal-desktop`), `rust/apps/web` TypeScript/Vitest/Vite, mock CDP/MCP/LLM E2E tests, Linux `blood` binary evaluation.
2. **GitHub Actions Windows runner (`windows-latest`):** Full workspace compile including `kaal-desktop`, Windows `cfg(windows)` codepaths (`WindowsBackend`, `WindowsCredentialStore`, `CREATE_NO_WINDOW`), NSIS/MSI/portable builds.
3. **Owner Windows hardware gates:** Installed `KAAL_0.4.0` / NOVA installer smoke test, real UIA/WGC multi-monitor DPI capture, global stop hotkey, WASAPI mic/speakers & wake word, live Google OAuth sign-in, Authenticode signing, and 8-hour soak.

> **CI / Release awareness:** `.github/workflows/rust-windows-build.yml` runs on **every push to `main`** (no `paths:` filter) and publishes an unsigned `v<version>-preview` prerelease. Keep `main` green and never push unverified half-states.

---

## Milestones

| Milestone | Scope | Devbox Gate | Windows CI Gate | Owner Hardware Gate |
|---|---|---|---|---|
| **M0** | Audit & baseline (`AUDIT.md`, `PLAN.md`, `DECISIONS.md`, `STATE.md`) | `fmt`, `clippy`, 354 Rust tests, 40 Web tests, build | N/A (`v0.4.0` already green) | Confirm license (`MIT` vs `Apache-2.0`) & repo URL |
| **M1** | Core reliability & safety P0s: approval resume + `action_hash` verification, live `CancellationToken` registry, startup `unfinished_tasks()` recovery, no-progress/duplicate-call detector, `redact_secrets` in `memory` & `audit.target`, bounded `FileAuditLog` reads + hash chain + rotation, `Origin`/`Host` validation | Unit + integration tests proving approval resumes & rejects mismatched `action_hash`, cancel aborts in-flight task, restart recovers interrupted tasks | Same tests on `windows-latest` | — |
| **M2** | Runtime hardening & hygiene: `CREATE_NO_WINDOW` across `builtin.rs`, `local.rs`, `kaal-mcp`, `kaal-browser`; `kill_on_drop(true)` on shell; `browser.close()` in `AppState::shutdown()`; remove unused `kaal-ai` from `kaal-updater`; real `healthy` / `TaskKind` / `spent_today_usd` wiring in `resolve_model`; unify `audit/` vs `logs/` paths (or document explicitly) | Clean `clippy` (0 manifest warnings), router budget/kind unit tests | Compile check on `windows-latest` | Confirm no console window flashes on Windows |
| **M3** | Security & credentials: `FileCredentialStore` hardening (document/warn or OS keyring on Unix), `WindowsCredentialStore::list_keys` (`CredEnumerateW`), `Google` token regex patterns in `redact_secrets`, HTTP MCP auth header wiring from `credential_key`, desktop token delivery hardened off URL query string if feasible | Unit tests for redaction, MCP auth headers, Origin/Host checks | `CredEnumerateW` compile & test | Live Google OAuth loopback PKCE test |
| **M4** | Desktop shell (`kaal-desktop`): single-instance plugin, native error dialog/screen on bootstrap failure, tray lifecycle polish, companion window | Review/typecheck frontend companion hooks | `cargo build -p kaal-desktop` + installers | Single-instance focus, tray close/reopen, error screen test |
| **M5** | `BLOOD` integration evaluation (`anomalyco/blood` `v0.0.26`, MIT): evaluate pinned asset + `SHA256SUMS.txt` verification, bounded subprocess adapter, clean separation from core | Linux `blood-0.0.26-linux-x86_64.tar.gz` smoke test (if enabled by owner) | Windows zip checksum & path test | Real Windows runtime check |
| **M6** | Computer use (`kaal-computer`): wire OS clipboard (replace `MemoryClipboard` in `state.rs:221`), wire `VisionOcr` when vision model configured (plus optional local OCR), WGC capture upgrade + multi-monitor virtual screen support, global stop hotkey | Trait/mock tests for OCR fallback & stop signal | `windows-latest` compile of WGC/hotkey/clipboard | Real multi-monitor DPI click/capture + emergency stop |
| **M7** | Browser agent (`kaal-browser`): ephemeral/free CDP port instead of hardcoded `9222` (prevent hijacking existing Chrome), graceful browser close on shutdown, evaluate MIT `BUADive` patterns for structured DOM actions while keeping `fence_untrusted` | Mock CDP tests (port selection, shutdown, fencing) | `windows-latest` compile | Real Chrome/Edge isolated profile run |
| **M8** | Voice (`kaal-voice`): `CREATE_NO_WINDOW` in `local.rs`, real native audio device listing (or honest UI reporting), end-to-end STT/TTS error & barge-in tests | `kaal-voice` unit tests + frontend `Live.tsx` tests | `windows-latest` compile | Real WASAPI mic/speakers, wake word, barge-in |
| **M9** | UI & UX polish (`rust/apps/web`): approval resume UX & live task progress, honest capability badges (`UnavailableOcr` / `MemoryClipboard` / hardware voice status), error recovery & accessibility verification | `tsc`, `vitest`, `vite build`, browser QA (desktop + mobile) | Bundled into Tauri installers | Owner visual & workflow sign-off |
| **M10** | Release readiness & soak: installer verification, SBOM/license bundle consistency (post owner license decision), Authenticode signing (if secrets configured), 8h soak test | Full CI green | NSIS + MSI + Portable ZIP built | Installed exe smoke + 8h Windows soak + release tag |

---

## Subagent File Ownership Matrix

Single-writer policy: **only one subagent writes to a given file at a time (serial handoff on `main`).**

| Subagent | Primary Owned Paths | Shared Contracts / Forbidden Paths |
|---|---|---|
| `CORE` | `rust/crates/kaal-core/`, `rust/crates/kaal-security/`, `rust/crates/kaal-storage/`, `rust/crates/kaal-agent/`, `rust/crates/kaal-memory/`, `rust/crates/kaal-model-router/`, `rust/crates/kaal-tools/`, `rust/crates/kaal-updater/`, `rust/apps/api/src/{routes.rs,state.rs,main.rs,lib.rs}` | Must coordinate `routes.rs`/`state.rs` edits serially with `INTEG`, `COMPUTER`, `BROWSER`, `VOICE` |
| `UI` | `rust/apps/web/` | API DTO changes require prior agreement with `CORE` |
| `INTEG` | `rust/crates/kaal-mcp/`, `rust/crates/kaal-integrations/`, `rust/apps/api/src/{oauth.rs,google_oauth/}`, `rust/crates/kaal-automation/`, `rust/crates/kaal-sync/` | Coordinate `state.rs` registration hooks with `CORE` |
| `BLOOD` | Dedicated new crate/adapter (e.g., `rust/crates/kaal-blood/`) if approved + pinned asset checksums | Do not modify `kaal-core` or `routes.rs` directly without handoff |
| `COMPUTER` | `rust/crates/kaal-computer/` | Coordinate `state.rs` backend/OCR/clipboard wiring with `CORE` |
| `BROWSER` | `rust/crates/kaal-browser/` | Coordinate `state.rs` shutdown/port hooks with `CORE` |
| `VOICE` | `rust/crates/kaal-voice/` | Coordinate `routes.rs` voice endpoints with `CORE` |
| `VERIFY` | Read-only across code; may update `docs/nova/STATE.md` verification results | Never modifies application code |

---

## Shared Interface Contracts (Before Parallelism)

1. **Approval Resume Contract (`CORE` -> `UI`):** `POST /api/approvals/{id}` accepts `{ decision: "approve" | "deny", actionHash?: string }`, verifies stored `action_hash` against current step arguments, transitions `task` / `step`, and resumes/executes (or fails on deny/mismatch), emitting `KaalEvent::{StepUpdated, TaskUpdated, ToolStarted, ToolFinished}`.
2. **Task Cancellation Contract (`CORE`):** `AppState` holds `active_tasks: RwLock<HashMap<TaskId, CancellationToken>>`; `POST /api/tasks/{id}/cancel` triggers the token and updates DB.
3. **Audit Entry Contract (`CORE`):** Both `target` and `detail` pass through `redact_secrets`. JSONL lines append `prevHash`/`hash` (SHA-256 chain) and `recent(limit)` reads backward in bounded chunks.
4. **Honest Status Contract (`CORE`/`COMPUTER`/`VOICE` -> `UI`):** Status endpoints expose real runtime capability flags (`clipboardBackend`, `ocrEngine`, `audioCapture`), never claiming OS capability when backed by an in-memory fallback.
5. **Subprocess Hygiene Contract (all crates):** Every background/CLI `Command::new` on Windows uses `CREATE_NO_WINDOW` (`0x0800_0000`) and sets `kill_on_drop(true)` when owned by a request/session lifetime.
