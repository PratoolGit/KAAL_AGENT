# KAAL NOVA — Architecture Decision Records (ADRs)

## ADR-001: Canonical Codebase is `rust/`
- **Date:** 2026-12-29
- **Status:** Accepted
- **Context:** The repository contains two generations: legacy root TypeScript/Fastify/PGlite (`apps/`, `services/api/`, `packages/`) and the active Rust/Tauri 2/React 19 workstation (`rust/`).
- **Decision:** All KAAL NOVA development targets `rust/` exclusively. Legacy root directories remain untouched unless the owner explicitly directs removal/archival.
- **Evidence:** `v0.4.0` release (`f703b445`) ships exclusively from `rust/` via `rust-ci.yml` and `rust-windows-build.yml`; root `node_modules` is absent on this VM and last touched at `a26741f`.

## ADR-002: Escalate License & Repository Metadata Mismatch to Owner
- **Date:** 2026-12-29
- **Status:** Proposed (awaiting owner decision)
- **Context:** Root `LICENSE` and `rust/LICENSE` declare **MIT License** (`Copyright (c) 2026 PratoolGit`), and `rust-windows-build.yml` packages `rust/LICENSE` into `KAAL-Portable-x64.zip`. However, `rust/Cargo.toml` sets `license = "Apache-2.0"` and `repository = "https://github.com/PratoolGit/KAAL"` (missing `_AGENT`). All 19 Rust crates inherit those fields.
- **Decision:** Do **not** alter `LICENSE`, `rust/LICENSE`, or `rust/Cargo.toml` during Phase 0. Escalate to the repository owner to pick either `MIT` or `Apache-2.0` uniformly and fix `repository` to `https://github.com/PratoolGit/KAAL_AGENT`.
- **Consequences:** Third-party crates include `MPL-2.0` (`cssparser`, `cssparser-macros`, `dtoa-short`, `option-ext`, `selectors`) and dual-licensed `MIT OR Apache-2.0 OR LGPL-2.1-or-later` (`r-efi`), all compatible with either MIT or Apache-2.0 distribution when notices are respected.

## ADR-003: Three-Tier Verification Strategy (Linux Devbox + Windows CI + Owner Hardware)
- **Date:** 2026-12-29
- **Status:** Accepted
- **Context:** The devbox VM runs Ubuntu 24.04 without WebKitGTK dev headers (`kaal-desktop` fails to build locally) and without Windows OS APIs/hardware.
- **Decision:** Validate Rust logic (`--exclude kaal-desktop`) and `rust/apps/web` on the Linux devbox; validate full workspace + `kaal-desktop` + `cfg(windows)` compilation + installers on GitHub Actions `windows-latest`; reserve UIA/WGC, multi-monitor DPI, WASAPI audio, global hotkey, live Google OAuth, and 8h soak for owner Windows hardware gates.
- **Consequences:** Windows-only capabilities stay `BLOCKED` or `IMPLEMENTED-UNVERIFIED` until verified on the matching tier. Never promote status from mock tests or compilation alone.

## ADR-004: Single-Writer Serial Subagent Editing on `main`
- **Date:** 2026-12-29
- **Status:** Accepted
- **Context:** Workflow operates directly on `main` with no feature branches/worktrees, and `pre-nova-baseline` marks `f703b44557adbe2de28e1dd56d10b0fa5e0b4d2d`.
- **Decision:** Only one subagent writes to overlapping files at a time; Orchestrator pushes only after `VERIFY` passes. Never force-push or rewrite `main`.

## ADR-005: Master Execution Prompt Tracking
- **Date:** 2026-12-29
- **Status:** Accepted
- **Context:** The Master Execution Prompt was supplied in chat and is not yet committed to `docs/nova/MASTER_PROMPT.md`.
- **Decision:** Do not fabricate a substitute `MASTER_PROMPT.md`. Record in `AUDIT.md` and `STATE.md` that the spec was supplied in chat and is simply not yet committed on disk (non-blocking).

## ADR-006: Awareness of Auto-Publishing Preview Release Workflow
- **Date:** 2026-12-29
- **Status:** Accepted
- **Context:** `.github/workflows/rust-windows-build.yml` has **no `paths:` filter** and publishes/overwrites prerelease `v<version>-preview` on every push to `main` (including docs-only commits).
- **Decision:** Treat every push to `main` as a preview release trigger. Defer adding a `paths:` filter until explicitly approved in a CI hygiene milestone.

## ADR-007: Blood Gate 1 Conditional Go (Default-OFF Pure Leaf Crate Only)
- **Date:** 2026-12-29
- **Status:** Accepted (Gate 1 verified on Linux x86-64; Gate 2 not started; Windows ABI blocked)
- **Context:** Empirical Gate 1 evaluation of `anomalyco/blood` `v0.0.26` (`blood 0.0.26 (#9278c48e, store vintage #33f2e756)`, MIT) on Linux x86-64 verified fast standalone/cdylib builds, `libc.so.6`-only linking, `BLOOD_CPU=x86-64` portability (`0` VEX ops), 6/6 FFI trap-class containment with thread isolation (8×2,000 rounds), and 16.3–212.1 ns/call FFI latency (full report in [BLOOD_ASSESSMENT.md](BLOOD_ASSESSMENT.md)). However, upstream `windows-bootstrap.md` is experimental on `0.x` and C ABI proofs have not been re-run on Windows since the store rewrite.
- **Decision:** Approve **CONDITIONAL GO** for Gate 2 limited strictly to pure, stateless, caller-owned-buffer leaf components behind a **default-OFF** Cargo feature flag with mandatory pure-Rust fallback and differential tests. Every Rust FFI wrapper must check `blood_last_trap_code() != 0` immediately on the same thread after each call.
- **Consequences:** No Blood code enters default builds until Gate 2 passes differential parity tests and Windows x86-64 ABI proof (`tools/verify/windows-abi/run_proof_windows.ps1`) executes on Windows hardware/CI.
