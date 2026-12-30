<div align="center">

<h1>KAAL</h1>

<p><strong>Local-first, permission-bounded personal AI workstation for Windows 11</strong></p>

<p>
  <a href="https://github.com/PratoolGit/KAAL_AGENT/releases/tag/v0.5.0"><img src="https://img.shields.io/badge/release-v0.5.0-6366f1?style=flat-square" alt="Release v0.5.0"></a>
  <a href="https://github.com/PratoolGit/KAAL_AGENT/actions/workflows/rust-ci.yml"><img src="https://github.com/PratoolGit/KAAL_AGENT/actions/workflows/rust-ci.yml/badge.svg?style=flat-square" alt="Rust CI"></a>
  <a href="https://github.com/PratoolGit/KAAL_AGENT/actions/workflows/ci.yml"><img src="https://github.com/PratoolGit/KAAL_AGENT/actions/workflows/ci.yml/badge.svg?style=flat-square" alt="KAAL CI"></a>
  <img src="https://img.shields.io/badge/Rust-1.85%2B-orange?style=flat-square&logo=rust" alt="Rust 1.85+">
  <img src="https://img.shields.io/badge/Tauri-2.x-24C8DB?style=flat-square&logo=tauri" alt="Tauri 2">
  <img src="https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react" alt="React 19">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-green?style=flat-square" alt="MIT License"></a>
</p>

<p>
  <a href="#-download-v050">Download</a> ·
  <a href="#-features">Features</a> ·
  <a href="#-architecture">Architecture</a> ·
  <a href="#-quick-start">Quick Start</a> ·
  <a href="#-safety--security">Safety</a> ·
  <a href="#-documentation">Docs</a>
</p>

</div>

---

KAAL is a native desktop AI assistant built in **Rust + Tauri 2 + React 19 + SQLite (WAL + FTS5)** under [`rust/`](rust/README.md). It plans, executes tools, remembers, speaks, drives a dedicated Chromium profile over CDP, compacts Windows UI Automation trees, talks to MCP servers, connects external accounts, and runs inside a strict safety kernel with tamper-evident audit logging and instant stop controls.

> **Honest status note:** KAAL `v0.5.0` ships verified safety-kernel, dual-brain routing/steering, browser CDP (verified end-to-end against Chrome 158), UI/companion, and pure-Rust desktop foundations (**491 automated tests passing**). Physical Windows hardware checks (UIA/WGC/DPI acceptance runs, mic/speaker voice tests), live third-party OAuth accounts, and Authenticode code signing remain tracked honestly in [`docs/nova/STATE.md`](docs/nova/STATE.md).

---

## Download (`v0.5.0`)

Installers are built on clean `windows-latest` runners via GitHub Actions ([`rust-windows-build.yml`](.github/workflows/rust-windows-build.yml)):

| Package | Format | Best for |
|---|---|---|
| [`KAAL_0.5.0_x64-setup.exe`](https://github.com/PratoolGit/KAAL_AGENT/releases/tag/v0.5.0) | NSIS installer | Standard Windows 11 install (current user, no admin required) |
| [`KAAL_0.5.0_x64_en-US.msi`](https://github.com/PratoolGit/KAAL_AGENT/releases/tag/v0.5.0) | MSI installer | Enterprise / Windows Installer deployments |
| [`KAAL-Portable-x64.zip`](https://github.com/PratoolGit/KAAL_AGENT/releases/tag/v0.5.0) | Portable archive | Extract and run without installing |

> **SmartScreen note:** Windows installers are unsigned unless Authenticode signing secrets are configured, so Windows SmartScreen may show a publisher warning on first run.

---

## Features

| Area | What KAAL does today | Status |
|---|---|---|
| **Dual-Brain Agent** | Deterministic zero-LLM **System 1** command router, **3-turn no-progress detector**, **mid-task steering** (`pause` / `resume` / `takeover` / `steer`), `max_duration` budget, and structured multi-step planning | ✅ Verified (automated) |
| **Safety Kernel** | SHA-256 **hash-chained audit log** with redacted `target` & `detail`, `action_hash`-bound single-shot approvals, `Deny`-policy re-enforcement, loopback `Host`/`Origin` CSRF & DNS-rebinding defense, crash recovery, and **Emergency Stop** (`POST /api/stop`, topbar button, Command Palette, `Ctrl+Shift+Esc`, tray menu) | ✅ Verified (automated) |
| **Browser Agent (CDP)** | Dedicated isolated Chromium profile on an ephemeral loopback port, RAII orphan cleanup, strict `validate_url`, tag-breakout-safe `fence_page_snapshot`, consequential action guard, and dedicated **Browser Agent** UI screen | ✅ Verified (live Chrome 158 E2E) |
| **Floating Companion** | Draggable, non-blocking overlay with live state (`idle` / `thinking` / `acting` / `verifying` / `paused` / `waiting` / `error`), Pause / Resume / Take Over / Stop controls, and live mid-task steering input | ✅ Verified (UI tests) |
| **Computer Use Foundations** | Compact UIA tree with stable short IDs & diffing (`compact.rs`), local **96×54 BT.601 luma settle detector** (`motion.rs`), zero-LLM semantic waits (`wait.rs`), multi-monitor negative-coord DPI helpers, argument-scoped `ComputerService::run`, and honest **Computer Use** screen | 🧪 Windows hardware pending |
| **Voice & Live Talk** | Local whisper.cpp & Piper/SAPI TTS with `CREATE_NO_WINDOW` & `kill_on_drop`, OpenAI speech fallback, `VoiceSession` mute & `turn_id` barge-in invalidation, and owner test script ([`VOICE_HARDWARE_TEST.md`](docs/nova/VOICE_HARDWARE_TEST.md)) | 🧪 Hardware pending |
| **Integrations & MCP** | Google OAuth (loopback PKCE), GitHub, WhatsApp Business (Meta Graph API + constant-time verify), OneDrive, Dropbox, MongoDB/PostgreSQL (remote **TLS enforced**), stdio/HTTP MCP with vaulted Bearer forwarding, canonical `tool_definition_hash`, and `mcp:<server>:<tool>` output fencing | 🧪 Live accounts pending |
| **Desktop Shell** | Single-instance PID lockfile guard (`kaal.lock` with stale-PID recovery), Windows startup failure notice, tray Show / Emergency Stop / Quit, and full graceful shutdown | ✅ CI compiled & tested (Ubuntu + Windows) |
| **Blood Gate 2 Leaves** | Standalone optional `rust/blood/kaal_leaf/` package (`kaal_leaf_system1_classify` + `kaal_leaf_secret_scan`), `BLOOD_CPU=x86-64` build (**111 KB**), **54/54** differential parity vectors — zero hard build dependency for Rust users | ✅ Verified (Linux x86-64) |

---

## Architecture

```mermaid
flowchart LR
  UI["React 19 UI + Companion<br/>(Tauri 2 WebView)"]
  API["kaal-api<br/>(Loopback Axum + SSE<br/>Token + Host/Origin Guard)"]
  SYS1["System 1 Router<br/>(Zero-LLM Fast Path)"]
  CORE["AgentRuntime (System 2)<br/>3-Turn No-Progress + Steering"]
  SEC["Safety Kernel<br/>Policy · Approvals (action_hash)<br/>Hash-Chained Audit Log"]
  DB[("SQLite WAL + FTS5<br/>+ OS Credential Vault")]
  WORKERS["Isolated Tool Workers<br/>Computer · Browser (CDP) · MCP · Voice · Integrations"]

  UI <-->|Bearer Token / SSE| API
  API --> SYS1
  API --> CORE
  CORE --> SEC
  SEC --> WORKERS
  CORE --> DB
  SEC --> DB
```

### Workspace Layout

- **`rust/crates/`** — 17 focused Rust crates: `kaal-core`, `kaal-security`, `kaal-storage`, `kaal-ai`, `kaal-model-router`, `kaal-memory`, `kaal-tools`, `kaal-agent`, `kaal-voice`, `kaal-computer`, `kaal-browser`, `kaal-mcp`, `kaal-integrations`, `kaal-automation`, `kaal-sync`, `kaal-realtime`, `kaal-updater`
- **`rust/apps/api/`** — loopback HTTP + SSE server (`kaal-api`)
- **`rust/apps/desktop/`** — native Tauri 2 shell (`kaal-desktop`)
- **`rust/apps/web/`** — React 19 + TypeScript + Vite UI (`kaal-web`)
- **`rust/blood/kaal_leaf/`** — standalone experimental Blood `v0.0.26` Gate 2 leaf package (optional, Rust fallback always default)
- **`apps/`, `services/`, `packages/`** — retained legacy TypeScript/Fastify/PGlite alpha prototype

---

## Quick Start

### Option 1 — Windows Installer (recommended)
Download **`KAAL_0.5.0_x64-setup.exe`** from the [Releases page](https://github.com/PratoolGit/KAAL_AGENT/releases/tag/v0.5.0), run it, and follow the onboarding wizard to add your AI model provider key (OpenRouter, OpenAI, Anthropic, Google AI Studio, Groq, NVIDIA NIM, or any local/OpenAI-compatible endpoint).

### Option 2 — Run from Source

<details>
<summary><strong>Build & test the active Rust + Web workstation</strong></summary>

```bash
# 1. Frontend (React 19 + Vite)
cd rust/apps/web
npm install
npx tsc --noEmit
npm test
npm run build

# 2. Rust core & API tests
cd ../..
cargo fmt --all -- --check
cargo clippy --workspace --exclude kaal-desktop --all-targets -- -D warnings
cargo test --workspace --exclude kaal-desktop
```

> On Windows or Linux with WebKitGTK dev headers installed, drop `--exclude kaal-desktop` to also compile and test the Tauri 2 shell.

</details>

<details>
<summary><strong>Optional: Build standalone Blood Gate 2 leaves (Linux x86-64)</strong></summary>

```bash
cd rust/blood/kaal_leaf
blood check
blood test
BLOOD_CPU=x86-64 blood build --emit cdylib --emit-header kaal_leaf.h -o /tmp/libkaal_leaf.so --release
```

Default KAAL builds **never** require the Blood compiler. See [`docs/nova/BLOOD_ASSESSMENT.md`](docs/nova/BLOOD_ASSESSMENT.md).

</details>

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+K` / `Cmd+K` | Open Command Palette |
| `Ctrl+Shift+Esc` / `Cmd+Shift+Esc` | **Emergency Stop** (cancels active runs & stops MCP servers) |
| `Esc` | Close active modal, drawer, or mobile sidebar |

---

## Safety & Security

<details>
<summary><strong>Expand security architecture summary</strong></summary>

- **Secrets isolation:** OS Credential Manager on Windows (`KAAL/` prefix) or AES-256-GCM vault elsewhere; secrets never enter SQLite, logs, prompts, or frontend state.
- **Redaction everywhere:** `redact_secrets` strips OpenAI/Anthropic/GitHub/Slack/JWT keys, Google API keys, Google OAuth tokens, MongoDB/PostgreSQL URI passwords, JSON token fields, and PEM private keys across errors, memory ingest, tool outputs, and audit entries (`target` & `detail`).
- **Tamper-evident audit trail:** `audit.jsonl` is SHA-256 hash-chained with `sync_data()` durability, bounded 1 MiB tail reads, oversized trailing-line protection, and `verify_chain()`.
- **Approval integrity:** Every approval stores a canonical SHA-256 `action_hash`. Decisions re-verify both stored and client-supplied hashes, re-evaluate `Deny` policy rules, reject terminal tasks, and execute once.
- **Untrusted content fencing:** Browser snapshots and MCP tool results wrap content in `<untrusted-content>` fences with tag-breakout neutralization (`</untrusted-content` → `<\/untrusted-content`).
- **Loopback defense:** Per-launch bearer token with constant-time comparison, strict IPv6-safe `Host` (DNS rebinding) and `Origin` (CSRF) validation.
- **Silent Windows subprocesses:** `CREATE_NO_WINDOW` and `kill_on_drop(true)` across shell, MCP, browser headless, computer launch, whisper.cpp, and TTS spawns.
- **Database TLS:** Remote MongoDB and PostgreSQL URLs enforce TLS/SSL by default.

</details>

---

## Verification Snapshot (`v0.5.0`)

| Suite | Result |
|---|---|
| Rust (`cargo test --workspace --exclude kaal-desktop`) | **436 passed**, 0 failed, 0 ignored (48 suites) |
| Web (`vitest run`) | **51 passed**, 0 failed (11 files) |
| Blood (`kaal_leaf`) | **4 passed**, 0 failed + **54/54** differential parity vectors |
| Live Headless Chrome E2E (`chrome_e2e`) | **Passed** against Google Chrome `158.0.8127.36` |
| GitHub Actions (`KAAL CI` + `Rust CI`) | **Green** on Ubuntu, Windows (`kaal-desktop`), and Web |

---

## Documentation

<details open>
<summary><strong>Browse documentation index</strong></summary>

- **Active Rust Workstation (`rust/`)**: [Overview](rust/README.md) · [Changelog](rust/CHANGELOG.md) · [Progress](rust/PROGRESS.md) · [Architecture](rust/docs/ARCHITECTURE.md) · [Building](rust/docs/BUILDING.md) · [Releasing](rust/docs/RELEASING.md) · [Security](rust/docs/SECURITY.md) · [Voice](rust/docs/VOICE.md) · [MCP](rust/docs/MCP.md) · [Integrations](rust/docs/INTEGRATIONS.md) · [Google Account](rust/docs/GOOGLE_ACCOUNT.md) · [Computer Control](rust/docs/COMPUTER_CONTROL.md)
- **KAAL NOVA Engineering Records (`docs/nova/`)**: [STATE](docs/nova/STATE.md) · [AUDIT](docs/nova/AUDIT.md) · [PLAN](docs/nova/PLAN.md) · [DECISIONS](docs/nova/DECISIONS.md) · [Blood Gate 1 Assessment](docs/nova/BLOOD_ASSESSMENT.md) · [Voice Hardware Test Script](docs/nova/VOICE_HARDWARE_TEST.md)
- **Asset Licenses**: [KAAL Asset Licenses](docs/design/KAAL-ASSET-LICENSES.md)

</details>

<details>
<summary><strong>Legacy Alpha Prototype (Node / Fastify / PGlite)</strong></summary>

The root `apps/`, `services/api/`, `packages/`, `scripts/`, and `Start-KAAL.bat` directories hold the earlier TypeScript alpha prototype retained for historical parity and `KAAL CI`. New development and Windows releases happen exclusively in [`rust/`](rust/README.md).

</details>

---

## License

Licensed under the [MIT License](LICENSE) (`Copyright (c) 2026 PratoolGit`).
