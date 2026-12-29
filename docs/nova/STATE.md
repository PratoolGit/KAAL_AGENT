# KAAL NOVA — Project State

- **Last updated:** 2026-12-29
- **Current milestone:** **M0 — Audit & Baseline (complete locally; awaiting Orchestrator/VERIFY review & push)**
- **Last good SHA:** `f703b44557adbe2de28e1dd56d10b0fa5e0b4d2d` (`v0.4.0`)
- **Baseline tag:** `pre-nova-baseline` -> `f703b44557adbe2de28e1dd56d10b0fa5e0b4d2d`
- **Branch:** `main` (no feature branches/worktrees; not pushed by AUDIT)
- **Spec note:** The Master Execution Prompt was supplied in chat and is not yet committed to `docs/nova/MASTER_PROMPT.md` on disk (not a blocking missing spec).

---

## Capability Status Snapshot

Strictly four statuses: `VERIFIED`, `IMPLEMENTED-UNVERIFIED`, `BLOCKED`, `NOT STARTED`.

| Capability | Status | Evidence / Reason |
|---|---|---|
| Rust workspace checks (`--exclude kaal-desktop`) | `VERIFIED` | `fmt` exit 0, `clippy -D warnings` exit 0 (1 warning: unused dep `kaal-ai` in `kaal-updater`), `354/354` tests passing across 44 suites |
| Web frontend (`rust/apps/web`) | `VERIFIED` | `tsc --noEmit` exit 0, Vitest `40/40` (9 files), `vite build` exit 0 |
| Chat & streaming (`Ask` + persistence) | `VERIFIED` | Mock E2E & frontend tests pass; live external LLM provider call is `IMPLEMENTED-UNVERIFIED` |
| Model routing & daily budget enforcement | `IMPLEMENTED-UNVERIFIED` | `state.rs:398,454,458` hardcodes `healthy: true`, `TaskKind::Chat`, `spent_today_usd: 0.0` |
| Tool policy check & built-in tools | `IMPLEMENTED-UNVERIFIED` | `MemoryClipboard` wired in `state.rs:221`; `cmd` lacks `CREATE_NO_WINDOW` & `kill_on_drop(true)` |
| Approval create & resume + `action_hash` check | `IMPLEMENTED-UNVERIFIED` | **Broken E2E:** `routes.rs:2373-2388` updates DB only; never resumes task or verifies `action_hash` |
| Task restart recovery (`unfinished_tasks`) | `NOT STARTED` | Repo helper `tasks.rs:87` exists but has zero production callers |
| Live task cancellation (`CancellationToken`) | `NOT STARTED` | `routes.rs:667` passes throwaway token; `cancel_task` updates DB only |
| No-progress / duplicate-call loop guard | `NOT STARTED` | Bounded by `max_steps` only (`kaal-agent/src/lib.rs:246`) |
| Memory FTS5 store/search/edit/delete/export | `VERIFIED` | Unit/API tests pass; secret redaction on ingest is `NOT STARTED` |
| Audit log (`FileAuditLog`) | `IMPLEMENTED-UNVERIFIED` | `detail` redacted; `target` **not** redacted; full-file unbounded `read_to_string`; no hash chain/rotation |
| Credentials (`FileCredentialStore`) | `VERIFIED` | Unit-tested AES-256-GCM vault; stores base64 `master.key` beside vault (`0o600` Unix-only) |
| Credentials (`WindowsCredentialStore`) | `BLOCKED` | Windows-only; `list_keys()` returns empty vec (`credentials.rs:357`) |
| Google OAuth loopback PKCE | `IMPLEMENTED-UNVERIFIED` | Mock HTTP transport tests pass; live browser sign-in requires owner |
| MCP client (stdio + HTTP) | `IMPLEMENTED-UNVERIFIED` | Mock Python fixture passes; missing `CREATE_NO_WINDOW`, HTTP `headers` not wired from vault |
| Computer use (`WindowsBackend` GDI/UIA) | `BLOCKED` | Linux VM; uses primary-monitor GDI `BitBlt` (no WGC), `UnavailableOcr` hardcoded, no stop hotkey |
| Browser agent (`kaal-browser` CDP) | `IMPLEMENTED-UNVERIFIED` | Mock WS CDP test passes; hardcoded port `9222`, missing `CREATE_NO_WINDOW`, not closed in `shutdown()` |
| Voice (STT/TTS/VAD/WASAPI) | `BLOCKED` | Linux VM (no audio hardware); `local.rs` missing `CREATE_NO_WINDOW`; no native WASAPI enumeration in Rust |
| Desktop shell (`kaal-desktop`) | `BLOCKED` | Linux VM missing WebKitGTK dev headers; missing single-instance plugin, companion window, native error screen |
| `kaal-desktop` auth header hardening | `NOT STARTED` | Query string `/?token=...` used (`lib.rs:74`); no `Origin`/`Host` validation in `authorize()` (`routes.rs:212`) |
| `BLOOD` integration (`anomalyco/blood` `v0.0.26`) | `NOT STARTED` | Upstream verified (`MIT`, `v0.0.26`); no adapter crate yet |
| Legacy root TS workspace checks | `BLOCKED` | Root `node_modules` not installed on VM (frozen legacy codebase) |

---

## Open Blockers

1. **Linux VM environment limits:** Cannot compile `kaal-desktop` (missing WebKitGTK dev headers) or run Windows-only tests (installed `.exe`, UIA/WGC, multi-monitor DPI, WASAPI mic/speakers, global stop hotkey, 8h Windows soak).
2. **Owner decision on license & repository metadata:** Root `LICENSE` and `rust/LICENSE` are `MIT`, while `rust/Cargo.toml` specifies `Apache-2.0` and `https://github.com/PratoolGit/KAAL` (missing `_AGENT`). Do not modify until owner confirms.
3. **Owner secrets / live verification gates:** Authenticode signing secrets (`WINDOWS_CERTIFICATE`, `WINDOWS_CERTIFICATE_PASSWORD`), live Google OAuth client, and real AI provider keys are not present in this audit VM.
4. **CI auto-preview trigger:** `rust-windows-build.yml` has no `paths:` filter and updates `v0.4.0-preview` on every push to `main`.

---

## Next Action

Hand off to `VERIFY` / Orchestrator to inspect `docs/nova/{AUDIT,PLAN,DECISIONS,STATE}.md`, push to `origin/main` if approved, confirm owner decision on `MIT` vs `Apache-2.0` + `repository` URL, and begin **M1 (Core reliability & safety P0s)** with `CORE`.
