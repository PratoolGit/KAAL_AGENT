<div align="center">

<a href="https://github.com/PratoolGit/KAAL_AGENT">
  <img src="docs/assets/kaal-hero.svg" alt="KAAL — Your Personal AI. Beyond Assistance." width="100%" />
</a>

<h1>KAAL</h1>

<p><strong>Your Personal AI. Beyond Assistance.</strong></p>

<p>
  <a href="https://github.com/PratoolGit/KAAL_AGENT/releases/tag/v0.5.0"><img src="https://img.shields.io/github/v/release/PratoolGit/KAAL_AGENT?style=flat-square&label=release&color=6366f1&labelColor=0b0f1b" alt="Latest Release"></a>
  <a href="https://github.com/PratoolGit/KAAL_AGENT/actions/workflows/rust-ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/PratoolGit/KAAL_AGENT/rust-ci.yml?branch=main&style=flat-square&label=Rust%20CI&labelColor=0b0f1b" alt="Rust CI"></a>
  <a href="https://github.com/PratoolGit/KAAL_AGENT/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/PratoolGit/KAAL_AGENT/ci.yml?branch=main&style=flat-square&label=KAAL%20CI&labelColor=0b0f1b" alt="KAAL CI"></a>
  <a href="https://github.com/PratoolGit/KAAL_AGENT/commits/main"><img src="https://img.shields.io/github/last-commit/PratoolGit/KAAL_AGENT/main?style=flat-square&color=22d3ee&labelColor=0b0f1b" alt="Last Commit"></a>
  <img src="https://img.shields.io/badge/Rust-1.85%2B-f97316?style=flat-square&labelColor=0b0f1b" alt="Rust 1.85+">
  <img src="https://img.shields.io/badge/Tauri-2.x-24c8db?style=flat-square&labelColor=0b0f1b" alt="Tauri 2">
  <img src="https://img.shields.io/badge/React-19-38bdf8?style=flat-square&labelColor=0b0f1b" alt="React 19">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-a78bfa?style=flat-square&labelColor=0b0f1b" alt="MIT License"></a>
</p>

<p>
  <a href="#overview">Overview</a> &nbsp;·&nbsp;
  <a href="#features">Features</a> &nbsp;·&nbsp;
  <a href="#capabilities">Capabilities</a> &nbsp;·&nbsp;
  <a href="#architecture">Architecture</a> &nbsp;·&nbsp;
  <a href="#integrations">Integrations</a> &nbsp;·&nbsp;
  <a href="#installation">Installation</a> &nbsp;·&nbsp;
  <a href="#configuration">Configuration</a> &nbsp;·&nbsp;
  <a href="#usage">Usage</a> &nbsp;·&nbsp;
  <a href="#security">Security</a> &nbsp;·&nbsp;
  <a href="#roadmap">Roadmap</a> &nbsp;·&nbsp;
  <a href="#contributing">Contributing</a> &nbsp;·&nbsp;
  <a href="#support">Support</a>
</p>

</div>

<p align="center"><img src="docs/assets/kaal-divider.svg" alt="" width="100%" /></p>

## Overview

**KAAL** is a local-first, permission-bounded personal AI agent engineered to **act**, not just answer. Built as a native **Rust + Tauri 2 + React 19 + SQLite (WAL + FTS5)** desktop workstation under [`rust/`](rust/README.md), it brings reasoning, tool execution, memory, voice, browser automation, MCP interoperability, and desktop controls into one unified runtime — guarded by a strict safety kernel.

| Vision Pillar | How KAAL approaches it |
| :--- | :--- |
| **Persistent Personal Assistance** | Single-instance desktop app with system tray, local SQLite storage, and a draggable Floating Companion overlay. |
| **Agentic Task Execution** | Dual-brain loop pairing a deterministic zero-LLM System 1 router with a structured System 2 planner, 3-turn no-progress guard, and live mid-task steering. |
| **Tool & Service Integrations** | Unified tool gateway covering built-in tools, Chrome DevTools Protocol (CDP), stdio/HTTP MCP servers, and external account connectors. |
| **Long-Term Memory** | Local SQLite + FTS5 full-text memory with secret redaction on ingest, tagging, editing, search, and JSON export. |
| **Voice Interaction** | Local whisper.cpp and Piper/Windows SAPI TTS with OpenAI fallback, `VoiceSession` mute & `turn_id` barge-in tracking, and Live Talk UI. |
| **Desktop & Future Cloud Seam** | Runs offline on Windows 11 with no runtime Node/Docker/Postgres dependency; includes a `kaal-sync` seam for future cloud/device pairing. |
| **Safety-First Autonomy** | Every consequential action is hash-bound (`action_hash`), policy-checked, logged in a SHA-256 hash-chained audit trail, and instantly stoppable. |

> **Honest Engineering Note:** KAAL distinguishes clearly between automated verification and real-world hardware proof. Release [`v0.5.0`](https://github.com/PratoolGit/KAAL_AGENT/releases/tag/v0.5.0) passes **491 automated tests** (436 Rust, 51 Web, 4 Blood Gate 2) plus live headless **Google Chrome 158** E2E checks and green Ubuntu/Windows CI. Physical Windows UIA/WGC/DPI acceptance runs, mic/speaker voice tests, live OAuth accounts, and Authenticode code signing are explicitly tracked as **In progress** below and in [`docs/nova/STATE.md`](docs/nova/STATE.md).

<p align="center"><img src="docs/assets/kaal-divider.svg" alt="" width="100%" /></p>

## Features

**Status Legend:**
- `Implemented` — Code is merged in `main` and exercised by automated tests or CI builds.
- `In progress` — Core implementation exists; requires physical Windows hardware, live accounts, or additional hardening.
- `Planned` — Designed or scoped for a future milestone; not yet implemented.

| Domain | Capability | Status | Source / Evidence |
| :--- | :--- | :---: | :--- |
| **AI & Routing** | Multi-provider adapters (OpenRouter, OpenAI, Anthropic, Google AI Studio, Groq, NVIDIA NIM, custom/local OpenAI-compatible) | `Implemented` | [`kaal-ai`](rust/crates/kaal-ai/) · [`kaal-model-router`](rust/crates/kaal-model-router/) |
| **AI & Routing** | Model routing modes (`automatic`, `manual`, `economy`, `quality`) & multi-model orchestrator | `Implemented` | `Settings.tsx` · `kaal-model-router` |
| **Agent Loop** | System 1 zero-LLM fast router, 3-turn no-progress detector, `max_duration` budget, pause/resume/takeover/steer | `Implemented` | [`kaal-agent`](rust/crates/kaal-agent/src/) · `tests/nova_agent.rs` |
| **Agent Loop** | User-approved reusable routines & automatic crash-safe task resumption | `Planned` | [`docs/nova/STATE.md`](docs/nova/STATE.md) |
| **Memory** | SQLite (WAL) + FTS5 semantic/episodic memory, secret redaction on ingest, tags, edit/delete/export | `Implemented` | [`kaal-memory`](rust/crates/kaal-memory/) · `Memory.tsx` |
| **Browser Agent** | Dedicated Chromium profile via CDP, ephemeral port, RAII orphan cleanup, URL guard, prompt-injection fencing, UI screen | `Implemented` | [`kaal-browser`](rust/crates/kaal-browser/) · live Chrome `158` E2E |
| **Computer Use** | Compact UIA tree + stable short IDs/diff, 96×54 BT.601 settle detector, semantic waits, multi-monitor DPI helpers, argument-scoped policy & clipboard | `Implemented` | [`kaal-computer`](rust/crates/kaal-computer/src/) · `Computer.tsx` |
| **Computer Use** | Windows Graphics Capture (WGC), Windows built-in OCR, global stop hotkey, 6×10 Windows hardware acceptance suite | `In progress` | [`docs/nova/STATE.md`](docs/nova/STATE.md) |
| **Voice** | Local whisper.cpp & Piper/SAPI TTS (`CREATE_NO_WINDOW`, `kill_on_drop`), OpenAI fallback, `VoiceSession` mute & `turn_id` barge-in | `Implemented` | [`kaal-voice`](rust/crates/kaal-voice/) · `Live.tsx` |
| **Voice** | Native WASAPI/`cpal`, Silero VAD, true streaming STT/TTS, hardware AEC, physical mic/speaker test run | `In progress` | [`VOICE_HARDWARE_TEST.md`](docs/nova/VOICE_HARDWARE_TEST.md) |
| **Desktop Shell** | Tauri 2 window, system tray (Show / Emergency Stop / Quit), single-instance PID lockfile, Windows startup error notice | `Implemented` | [`kaal-desktop`](rust/apps/desktop/src-tauri/src/lib.rs) · Windows CI |
| **Desktop Companion** | Draggable in-app Floating Companion overlay with live state, Pause/Resume/Take Over/Stop, and steering input | `Implemented` | [`CompanionOverlay.tsx`](rust/apps/web/src/components/CompanionOverlay.tsx) |
| **MCP & Tools** | Stdio & Streamable HTTP MCP, vaulted Bearer forwarding, canonical `tool_definition_hash`, `<untrusted-content>` fencing | `Implemented` | [`kaal-mcp`](rust/crates/kaal-mcp/) · `tests/mcp.rs` |
| **Databases** | MongoDB & PostgreSQL connectors with **remote TLS enforcement** | `In progress` | [`database.rs`](rust/crates/kaal-integrations/src/database.rs) (live DB pending) |
| **Integrations** | Google (OAuth loopback PKCE, Gmail/Calendar/Drive/Sheets), GitHub, WhatsApp Business, OneDrive, Dropbox | `In progress` | [`kaal-integrations`](rust/crates/kaal-integrations/) (live accounts pending) |
| **Security** | OS Credential Manager / AES-256-GCM vault, SHA-256 hash-chained `audit.jsonl`, `action_hash` approvals, `Deny` enforcement, IPv6-safe `Host`/`Origin` guard | `Implemented` | [`kaal-security`](rust/crates/kaal-security/) · `tests/safety_kernel.rs` |
| **Cloud Sync** | Local `sync_queue` & `kaal-sync` adapter seam for future Android / cloud device pairing | `Planned` | [`kaal-sync`](rust/crates/kaal-sync/) |
| **Blood Leaves** | Standalone optional `blood v0.0.26` Gate 2 leaf package (`system1_classify` + `secret_scan`), 111 KB, 54/54 parity vectors | `Implemented` | [`rust/blood/kaal_leaf/`](rust/blood/kaal_leaf/README.md) · Linux verified |

<p align="center"><img src="docs/assets/kaal-divider.svg" alt="" width="100%" /></p>

## Capabilities

<p align="center">
  <img src="docs/assets/kaal-workflow.svg" alt="KAAL Workflow: USER → KAAL → REASONING → TOOLS → EXECUTION → RESULT" width="100%" />
</p>

<details>
<summary><strong>Dual-Brain Intelligence — System 1 Fast Path + System 2 Planning</strong></summary>

- **System 1 (`system1.rs` / `POST /api/system1/route`):** Deterministic, zero-LLM router for instant commands (`stop`, `cancel`, `halt`, `pause`, `resume`, `take over`, `open <app>`, `scroll`, `screenshot`, `list windows`, media controls). Never depends on a model or the network.
- **Automatic Escalation:** Ambiguity, multi-step connectors (`and then`, `;`), consequential verbs (`delete`, `send`, `buy`, `pay`, `format`, `rm`), failed verification, or unexpected dialogs escalate automatically to System 2.
- **No-Progress & Budget Guards (`progress.rs`):** Stops cleanly after 3 consecutive identical tool/observation turns and enforces `max_duration` timeouts.
- **Mid-Task Steering (`steering.rs`):** Live corrections pushed via `POST /api/agent/steer` are injected into the next planning turn without restarting the task.

</details>

<details>
<summary><strong>Perception & Automation — Browser CDP + Computer Use Foundations</strong></summary>

- **Direct CDP Browser Agent (`kaal-browser`):** Launches an isolated Chromium profile on an ephemeral loopback port (`0`), connects directly to the page target (`/json/list`), cleans up child processes via RAII `ChildGuard`, rejects non-HTTP(S) schemes, and neutralizes `</untrusted-content` prompt-injection breakouts.
- **Computer Use Engine (`kaal-computer`):** Compacts UI Automation trees into stable short IDs (`e1..eN`) with structural diffing (`compact.rs`), detects screen settling with a zero-dependency **96×54 BT.601 luma** sampler (`motion.rs`), waits locally on elements/text/settlement without extra LLM calls (`wait.rs`), and handles negative multi-monitor coordinates with per-monitor DPI math.

</details>

<details>
<summary><strong>Desktop Experience — Obsidian Workstation UI + Floating Companion</strong></summary>

- **Focused Screens:** Home, Chat (streaming, pin/rename, smart auto-scroll), Live Talk, Computer Use, Browser Agent, Tasks, Agents, Activity Center, Integrations (with consumer-first Google Account flow), MCP Tools, Memory, Automations, Settings, and first-run Onboarding Wizard.
- **Floating Companion (`CompanionOverlay.tsx`):** Draggable, non-blocking overlay persisted in `localStorage` with live state indicator, **Pause**, **Resume**, **Take Over**, **Stop**, and a quick mid-task steering bar.
- **Accessible & Responsive:** Keyboard navigation, focus-trapped modals/drawers, skip link, WCAG AA contrast, light/dark themes, and mobile layout support.

</details>

<p align="center"><img src="docs/assets/kaal-divider.svg" alt="" width="100%" /></p>

## Architecture

### 1. High-Level System Architecture

```mermaid
flowchart TB
  subgraph Client["Desktop Shell (Tauri 2 + React 19)"]
    UI["Obsidian Workstation UI<br/>14 Views + Command Palette"]
    COMP["Floating Companion<br/>State · Pause · Steer · Stop"]
  end

  subgraph Core["In-Process Rust Core (kaal-api · Loopback Only)"]
    AUTH["Authorize Middleware<br/>Bearer Token + IPv6 Host/Origin"]
    SYS1["System 1 Router<br/>Zero-LLM Fast Path"]
    AGENT["AgentRuntime (System 2)<br/>Progress Guard · Steering"]
    ROUTER["Model Router & AI Layer<br/>OpenAI · Anthropic · Gemini · Local"]
    SEC["Safety Kernel<br/>Policy · Approvals (action_hash)<br/>Hash-Chained Audit"]
    STORE[("SQLite WAL + FTS5<br/>Memory · Tasks · History")]
    VAULT[("Credential Vault<br/>Win CredMgr / AES-256-GCM")]
  end

  subgraph Workers["Tool & External Integration Layer"]
    COMPW["kaal-computer<br/>UIA · 96×54 Motion · Waits"]
    BROW["kaal-browser<br/>Isolated Chrome CDP"]
    MCPW["kaal-mcp<br/>Stdio · Streamable HTTP"]
    VOICE["kaal-voice<br/>Whisper · Piper/SAPI · OpenAI"]
    INTEG["kaal-integrations<br/>Google · GitHub · WA · DBs · Cloud"]
    AUTO["kaal-automation<br/>Scheduler · Workflows"]
  end

  UI <-->|HTTP + SSE| AUTH
  COMP <-->|Control & Steer| AUTH
  AUTH --> SYS1
  AUTH --> AGENT
  AUTH --> SEC
  AGENT <--> ROUTER
  AGENT <--> STORE
  AGENT --> SEC
  SEC --> VAULT
  SEC --> COMPW
  SEC --> BROW
  SEC --> MCPW
  SEC --> VOICE
  SEC --> INTEG
  AUTO --> SEC
```

### 2. Agent Task-Execution & Approval Flow

```mermaid
sequenceDiagram
  actor User
  participant UI as UI / Companion
  participant API as kaal-api
  participant S1 as System 1 Router
  participant S2 as AgentRuntime (System 2)
  participant SEC as Safety Kernel
  participant Tool as Tool / MCP / Browser

  User->>UI: Send prompt or voice command
  UI->>API: POST /api/chat (or /api/system1/route)
  API->>S1: Check deterministic fast path
  alt High-confidence safe command
    S1-->>UI: Execute Stop / Pause / Resume / App action
  else Needs reasoning or consequential action
    S1->>S2: Escalate with structured context + memory
    loop Planning turn (max steps, duration, 3-turn no-progress)
      S2->>SEC: Evaluate policy (category, risk, real args)
      alt Verdict = Deny
        SEC-->>S2: Block + audit (approval.policy_denied)
      else Verdict = Ask
        SEC-->>UI: Pending approval with SHA-256 action_hash
        User->>UI: Approve (bound to action_hash) or Deny
        UI->>API: POST /api/approvals/{id}
        API->>SEC: Re-verify hash + Deny rules + terminal state
        SEC->>Tool: Execute once & redact output
      else Verdict = Allow
        SEC->>Tool: Execute with timeout & kill_on_drop
      end
      Tool-->>S2: Redacted, fenced result
    end
    S2-->>UI: Verified answer / honest error + audit entry
  end
```

### 3. Integration & MCP Flow

```mermaid
flowchart LR
  USER["User (Settings / Integrations / MCP)"]
  OAUTH["Loopback OAuth (PKCE + state)<br/>or Vaulted Secret Input"]
  VAULT[("OS Credential Manager<br/>/ AES-256-GCM Vault")]
  REG["ToolRegistry<br/>(unregisters on disconnect)"]
  FENCE["Untrusted Output Fence<br/>& Secret Redaction"]
  EXT["Google · GitHub · WhatsApp<br/>OneDrive · Dropbox · DBs · MCP"]

  USER --> OAUTH --> VAULT
  VAULT -->|"Bearer / Refresh Token"| EXT
  EXT -->|"tool_definition_hash check"| REG
  EXT -->|"Raw response"| FENCE
  FENCE -->|"Data only (never authority)"| REG
```

<p align="center"><img src="docs/assets/kaal-divider.svg" alt="" width="100%" /></p>

## Integrations

| Integration | Auth / Transport | Safety Controls | Status |
| :--- | :--- | :--- | :---: |
| **Google (Gmail, Calendar, Drive, Sheets)** | Desktop OAuth 2.0 loopback redirect + PKCE + `state` validation | Incremental scopes, no embedded confidential web secret, real API health check | `In progress` |
| **WhatsApp Business** | Meta Graph API (`v21.0`) | Constant-time `verify_token` check, HMAC webhook signature verification, official APIs only | `In progress` |
| **GitHub** | REST API with vaulted PAT | Real `GET /user` health check, secret-free tool registration | `In progress` |
| **OneDrive & Dropbox** | Microsoft Graph / Dropbox OAuth + token refresh bundle | Auto-refresh before expiry, real account verification call | `In progress` |
| **MongoDB & PostgreSQL** | Connection string in secure vault | **Remote TLS enforced** (`mongodb+srv://`, `tls=true`, `sslmode=require+`); plaintext allowed on loopback only | `In progress` |
| **MCP Servers (Local & Remote)** | Stdio (`CREATE_NO_WINDOW`, `kill_on_drop`) & Streamable HTTP | Vaulted Bearer forwarding, canonical `tool_definition_hash`, `mcp:<server>:<tool>` output fencing, prefix unregister on stop | `Implemented` |

> See [`rust/docs/INTEGRATIONS.md`](rust/docs/INTEGRATIONS.md), [`rust/docs/GOOGLE_ACCOUNT.md`](rust/docs/GOOGLE_ACCOUNT.md), and [`rust/docs/MCP.md`](rust/docs/MCP.md) for setup guides and OAuth verification notes.

<p align="center"><img src="docs/assets/kaal-divider.svg" alt="" width="100%" /></p>

## Installation

### Prebuilt Windows Packages (`v0.5.0`)

Built on clean `windows-latest` runners via [`.github/workflows/rust-windows-build.yml`](.github/workflows/rust-windows-build.yml):

| Package | Format | Notes |
| :--- | :--- | :--- |
| [`KAAL_0.5.0_x64-setup.exe`](https://github.com/PratoolGit/KAAL_AGENT/releases/tag/v0.5.0) | NSIS installer | Recommended — installs for current user (no admin required) |
| [`KAAL_0.5.0_x64_en-US.msi`](https://github.com/PratoolGit/KAAL_AGENT/releases/tag/v0.5.0) | MSI installer | Standard Windows Installer deployment |
| [`KAAL-Portable-x64.zip`](https://github.com/PratoolGit/KAAL_AGENT/releases/tag/v0.5.0) | Portable ZIP | Extract and run `KAAL.exe` without installing |

> **Unsigned build notice:** Authenticode signing secrets are not yet configured, so Windows SmartScreen may warn on first run.

### Developer Setup & Build from Source

<details>
<summary><strong>Prerequisites & Development Commands</strong></summary>

**Prerequisites:**
- **Rust** `1.85+` (stable toolchain with `rustfmt` and `clippy`)
- **Node.js** `22+` and `npm`
- **Windows:** Visual Studio C++ Build Tools + WebView2 (included on Windows 11)
- **Linux (optional for Tauri shell):** `libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev patchelf`

```bash
# Clone the repository
git clone https://github.com/PratoolGit/KAAL_AGENT.git
cd KAAL_AGENT

# 1. Build and test the React 19 UI
cd rust/apps/web
npm install
npx tsc --noEmit
npm test
npm run build

# 2. Verify the Rust workspace (drop --exclude kaal-desktop on Windows or Linux with WebKitGTK)
cd ../..
cargo fmt --all -- --check
cargo clippy --workspace --exclude kaal-desktop --all-targets -- -D warnings
cargo test --workspace --exclude kaal-desktop

# 3. Run the local API server (serves built frontend from rust/apps/web/dist)
cargo run -p kaal-api
```

</details>

<details>
<summary><strong>Building the Native Windows Desktop App (Tauri 2)</strong></summary>

```powershell
# Build frontend first
cd rust/apps/web
npm install
npm run build

# Build NSIS or MSI installer
cd ../desktop/src-tauri
cargo install tauri-cli --version "^2" --locked
cargo tauri build --bundles nsis
cargo tauri build --bundles msi
```

</details>

<details>
<summary><strong>Optional: Standalone Blood Gate 2 Leaf Package (Linux x86-64)</strong></summary>

Default KAAL builds **never** require Blood. To build and test the standalone pure leaf package (`anomalyco/blood` `v0.0.26`):

```bash
cd rust/blood/kaal_leaf
blood check
blood test
BLOOD_CPU=x86-64 blood build --emit cdylib --emit-header kaal_leaf.h -o /tmp/libkaal_leaf.so --release
```

See [`docs/nova/BLOOD_ASSESSMENT.md`](docs/nova/BLOOD_ASSESSMENT.md) and [`rust/blood/kaal_leaf/README.md`](rust/blood/kaal_leaf/README.md).

</details>

<p align="center"><img src="docs/assets/kaal-divider.svg" alt="" width="100%" /></p>

## Configuration

KAAL stores user credentials in the **OS Credential Manager** (Windows) or an **AES-256-GCM encrypted vault** (non-Windows) — never in `.env`, SQLite, or logs. All runtime environment variables below are **optional** overrides read directly by `rust/apps/api`:

| Variable | Required | Default | Purpose |
| :--- | :---: | :--- | :--- |
| `KAAL_DATA_DIR` | Optional | OS app data dir | Override SQLite DB, logs, vault, and lockfile location |
| `KAAL_WORKSPACE` | Optional | Current dir | Default workspace directory for file/shell tools |
| `KAAL_BIND` | Optional | `127.0.0.1` | Loopback bind address (validated by `Host`/`Origin` middleware) |
| `KAAL_PORT` | Optional | `12345` | HTTP port for standalone `kaal-api` (`kaal-desktop` picks ephemeral port `0`) |
| `KAAL_TOKEN` | Optional | Random UUID | Per-launch bearer token for standalone `kaal-api` |
| `KAAL_WEB_DIST` | Optional | `apps/web/dist` | Path to built frontend assets |
| `KAAL_APP_EXE` | Optional | Current exe | Executable path registered for Windows startup |
| `KAAL_GOOGLE_CLIENT_ID` | Optional | — | Desktop OAuth public client ID (owner-configured) |
| `KAAL_GOOGLE_CLIENT_SECRET` | Optional | — | Optional OAuth client secret if required by provider setup |
| `KAAL_BROWSER_OPENER` | Optional | System default | Override executable used to open OAuth consent URLs |
| `KAAL_UPDATE_ENDPOINT` | Optional | — | Update manifest endpoint for `kaal-updater` |
| `KAAL_UPDATE_PUBKEY` | Optional | — | Ed25519 public key for verifying update signatures |

> Never commit `.env` files, API keys, refresh tokens, user databases, or screenshots containing personal data. The root [`.env.example`](.env.example) belongs to the retained legacy TypeScript alpha prototype.

<p align="center"><img src="docs/assets/kaal-divider.svg" alt="" width="100%" /></p>

## Usage

1. **Launch KAAL** (`KAAL.exe` or `cargo run -p kaal-api`).
2. **Complete Onboarding** to add at least one model provider key (OpenRouter, OpenAI, Anthropic, Google AI Studio, Groq, NVIDIA NIM, or a local OpenAI-compatible server like Ollama/LM Studio).
3. **Converse & Act:** Use **Home**, **Chat**, or **Live Talk** in Ask, Plan, Execute, or Autonomous modes.
4. **Supervise with the Companion:** Toggle the **Floating Companion** from the topbar or Command Palette to pause, resume, take over, steer mid-task, or trigger **Emergency Stop**.
5. **Inspect Everything:** Review every action, approval fingerprint, and redacted audit entry in **Activity Center** and **Tasks**.

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+K` / `Cmd+K` | Open Command Palette |
| `Ctrl+Shift+Esc` / `Cmd+Shift+Esc` | **Emergency Stop** (cancels active runs & stops MCP servers) |
| `Esc` | Close active modal, drawer, or mobile navigation |

<details>
<summary><strong>Troubleshooting</strong></summary>

- **Windows SmartScreen warning:** Expected on unsigned builds (`v0.5.0`). Verify the release URL matches `PratoolGit/KAAL_AGENT/releases/tag/v0.5.0` before proceeding.
- **Browser Agent reports Chrome missing:** Install Google Chrome or Microsoft Edge; KAAL launches a separate isolated profile on an ephemeral loopback port.
- **Approval returns `409 Conflict`:** The approval was already decided, tampered with, or its linked task is already terminal. Refresh **Tasks** / **Approvals**.
- **Remote database rejected:** Non-loopback `mongodb://` and `postgres://` URLs require TLS (`mongodb+srv://`, `tls=true`, or `sslmode=require|verify-ca|verify-full`).
- **Startup failure on desktop:** Check `logs/desktop.log` inside your KAAL data directory (`kaal.lock` auto-recovers stale PIDs).
- **Linux `cargo test` fails on `kaal-desktop`:** Pass `--exclude kaal-desktop` unless WebKitGTK dev headers are installed.

</details>

<p align="center"><img src="docs/assets/kaal-divider.svg" alt="" width="100%" /></p>

## Security

<details>
<summary><strong>Explore the KAAL Safety Kernel</strong></summary>

- **Vaulted Credentials:** Windows Credential Manager (`KAAL/` prefix) on Windows; AES-256-GCM encrypted vault elsewhere. `SecretString` redacts `Debug`/`Display` and zeroizes on drop.
- **Defense-in-Depth Redaction:** Strips API keys (`sk-`, `gh*_`, `xox*-`, `AKIA`, `AIza`), OAuth tokens (`ya29.`), JWTs, DB URI passwords (`mongodb(+srv)://`, `postgres(ql)://`), JSON secret fields (`api_key`, `token`, `secret`, `password`, `authorization`, `refresh_token`, `client_secret`, `access_token`), and PEM private key blocks across errors, memory ingest, tool outputs, and audit entries (`target` & `detail`).
- **Tamper-Evident Audit Log:** `audit.jsonl` chains every entry with SHA-256 (`prevHash` → `hash`), flushes via `sync_data()`, uses bounded 1 MiB tail reads, guards against oversized trailing lines, and exposes `verify_chain()`.
- **Bound Approvals:** Every approval computes a canonical SHA-256 `action_hash`. Decisions re-verify both stored and client hashes, re-evaluate `Deny` policy rules, refuse terminal tasks, block destructive shell patterns, and execute once.
- **Loopback Isolation:** Constant-time per-launch bearer token + strict IPv6-safe `Host` (DNS rebinding) and `Origin` (CSRF) validation.
- **Untrusted Data Fencing:** Browser snapshots and MCP tool outputs are wrapped in `<untrusted-content>` fences with case-insensitive `</untrusted-content` breakout neutralization.
- **Silent Child Processes:** `CREATE_NO_WINDOW` and `kill_on_drop(true)` across shell, MCP stdio, computer launch, browser headless, whisper.cpp, and Piper/SAPI TTS.

Report security vulnerabilities privately to the maintainer before public disclosure. See [`rust/docs/SECURITY.md`](rust/docs/SECURITY.md).

</details>

<p align="center"><img src="docs/assets/kaal-divider.svg" alt="" width="100%" /></p>

## Roadmap

<details open>
<summary><strong>Core Agent &amp; Memory</strong></summary>

- [x] System 1 zero-LLM fast router & automatic System 2 escalation
- [x] 3-turn no-progress detector & `max_duration` budget
- [x] Mid-task steering (`steer`, `pause`, `resume`, `takeover`)
- [x] SQLite (WAL) + FTS5 memory with secret redaction on ingest & export
- [ ] User-approved reusable routine recording & replay
- [ ] Safe crash-resumable task checkpoints (`needs_review` workflow)

</details>

<details>
<summary><strong>Voice Experience</strong></summary>

- [x] Local whisper.cpp & Piper/Windows SAPI TTS with `CREATE_NO_WINDOW` & `kill_on_drop`
- [x] `VoiceSession` mute suppression & `turn_id` barge-in invalidation
- [ ] Native WASAPI / `cpal` audio I/O & device hot-plug handling
- [ ] Silero VAD, acoustic echo cancellation (AEC), and true streaming STT/TTS
- [ ] Pinned model downloader with SHA-256 verification
- [ ] Completed Windows hardware test report ([`VOICE_HARDWARE_TEST.md`](docs/nova/VOICE_HARDWARE_TEST.md))

</details>

<details>
<summary><strong>Desktop, Browser &amp; Blood</strong></summary>

- [x] Direct Chrome CDP client (verified live on Chrome `158.0.8127.36`) + Browser Agent UI
- [x] Compact UIA tree/diff, 96×54 settle detector, semantic waits, DPI math, Computer Use UI
- [x] Draggable Floating Companion overlay & Tauri tray Emergency Stop / PID lockfile
- [x] Blood Gate 1 spike ([`BLOOD_ASSESSMENT.md`](docs/nova/BLOOD_ASSESSMENT.md)) & Gate 2 standalone leaf (`kaal_leaf`)
- [ ] Windows Graphics Capture (WGC), built-in Windows OCR & global emergency hotkey
- [ ] 6×10 Windows hardware acceptance suite & 8-hour soak test
- [ ] Blood Windows x86-64 ABI proof (`run_proof_windows.ps1`)

</details>

<details>
<summary><strong>Integrations, Cloud &amp; Release</strong></summary>

- [x] Remote TLS enforcement for MongoDB/PostgreSQL & constant-time WhatsApp verification
- [x] HTTP MCP vaulted Bearer forwarding, `tool_definition_hash`, and output fencing
- [ ] Live-account verification for Google OAuth, WhatsApp Business, MongoDB, OneDrive, Dropbox
- [ ] Authenticode code signing, Ed25519 updater keys, SBOM & clean Windows 11 upgrade test
- [ ] Android & cloud pairing over the `kaal-sync` seam

</details>

<p align="center"><img src="docs/assets/kaal-divider.svg" alt="" width="100%" /></p>

## Contributing

<details>
<summary><strong>Repository Structure</strong></summary>

```text
KAAL_AGENT/
├── rust/                          # Active native desktop workstation (v0.5.0)
│   ├── apps/
│   │   ├── api/                   # Loopback Axum HTTP + SSE server (kaal-api)
│   │   ├── desktop/src-tauri/     # Native Tauri 2 shell, tray & PID lockfile (kaal-desktop)
│   │   └── web/                   # React 19 + TypeScript + Vite UI (kaal-web)
│   ├── crates/                    # 17 modular Rust crates:
│   │   ├── kaal-core              # Types, errors, HTTP abstraction, secret redaction
│   │   ├── kaal-security          # Policy engine, action_hash, hash-chained audit, vaults
│   │   ├── kaal-storage           # SQLite WAL + FTS5 schema & repositories
│   │   ├── kaal-ai                # OpenAI / Anthropic / Gemini / compatible adapters
│   │   ├── kaal-model-router      # Routing modes, scoring & orchestrator
│   │   ├── kaal-memory            # Redacted FTS5 memory store & context extraction
│   │   ├── kaal-tools             # ToolRegistry, builtin tools (CREATE_NO_WINDOW)
│   │   ├── kaal-agent             # System 1, System 2, progress guard, steering
│   │   ├── kaal-voice             # VAD, VoiceSession, local whisper/TTS, OpenAI speech
│   │   ├── kaal-computer          # UIA compact/diff, 96×54 motion, waits, DPI, Win32
│   │   ├── kaal-browser           # Direct CDP client, URL guard, injection fencing
│   │   ├── kaal-mcp               # Stdio & Streamable HTTP MCP client
│   │   ├── kaal-integrations      # Google, GitHub, WhatsApp, OneDrive, Dropbox, DBs
│   │   ├── kaal-automation        # Cron/event scheduler & workflow engine
│   │   ├── kaal-sync              # Future device/cloud sync seam
│   │   ├── kaal-realtime          # Live Talk responder abstraction
│   │   └── kaal-updater           # Signed update manifest client
│   ├── blood/kaal_leaf/           # Standalone optional Blood v0.0.26 Gate 2 leaves
│   └── docs/                      # Architecture, building, releasing, security, voice, MCP
├── docs/
│   ├── assets/                    # Bespoke SVG hero, workflow & divider graphics
│   ├── nova/                      # STATE, AUDIT, PLAN, DECISIONS, BLOOD, VOICE hw script
│   └── design/KAAL-ASSET-LICENSES.md
├── apps/, services/, packages/    # Legacy TypeScript / Fastify / PGlite alpha prototype
└── .github/workflows/             # KAAL CI, Rust CI (Ubuntu+Windows+Web), Windows installers
```

</details>

<details>
<summary><strong>API, Database &amp; Release Overview</strong></summary>

- **API surface (`kaal-api`):** Authenticated loopback REST + SSE (`/api/health`, `/api/bootstrap`, `/api/chat`, `/api/events`, `/api/stop`, `/api/system1/route`, `/api/agent/{status,steer,pause,resume,takeover}`, `/api/approvals/{id}`, `/api/tasks/{id}`, `/api/memory`, `/api/automations`, `/api/mcp`, `/api/integrations`, `/api/google/*`, `/api/computer/*`, `/api/browser/*`, `/api/voice/*`, `/api/activity`, `/api/settings`, `/api/permissions`).
- **Database (`kaal-storage`):** Single SQLite database in WAL mode with foreign keys enabled and embedded versioned migrations (`0001_init.sql`: 18 tables including FTS5 virtual indexes for messages and memory). Credentials never touch SQLite.
- **Release pipeline:** Pushing tag `v*` triggers [`.github/workflows/rust-windows-build.yml`](.github/workflows/rust-windows-build.yml) on `windows-latest`, running `cargo test --workspace`, building NSIS, MSI, and `KAAL-Portable-x64.zip`, and publishing the GitHub Release.
- **Latest automated verification (`v0.5.0`):** `436` Rust tests (48 suites), `51` Web tests (11 files), `4` Blood tests + `54/54` differential vectors, live Chrome `158` E2E, and green `KAAL CI` + `Rust CI` (Ubuntu, Windows, Web).

</details>

Follow [`rust/CONTRIBUTING.md`](rust/CONTRIBUTING.md):

1. Keep changes focused and add tests (provider/integration tests must not hit live external networks).
2. Run `cargo fmt --all`, `cargo clippy --workspace --exclude kaal-desktop --all-targets -- -D warnings`, and `cargo test --workspace --exclude kaal-desktop`.
3. Run `cd rust/apps/web && npx tsc --noEmit && npm test && npm run build`.
4. Never commit API keys, tokens, databases, logs, or build outputs.

<p align="center"><img src="docs/assets/kaal-divider.svg" alt="" width="100%" /></p>

## Support

| Resource | Link |
| :--- | :--- |
| **Latest Release (`v0.5.0`)** | [GitHub Releases](https://github.com/PratoolGit/KAAL_AGENT/releases/tag/v0.5.0) |
| **Bug Reports & Feature Requests** | [GitHub Issues](https://github.com/PratoolGit/KAAL_AGENT/issues) |
| **Live Engineering Status** | [`docs/nova/STATE.md`](docs/nova/STATE.md) |
| **Changelog** | [`rust/CHANGELOG.md`](rust/CHANGELOG.md) |
| **Security Architecture** | [`rust/docs/SECURITY.md`](rust/docs/SECURITY.md) |
| **License** | [MIT License](LICENSE) (`Copyright (c) 2026 PratoolGit`) |

<div align="center">
  <br />
  <a href="#top"><strong>↑ Back to Top</strong></a>
  <br /><br />
  <sub>Built with Rust, Tauri 2, React 19, and SQLite &nbsp;·&nbsp; KAAL — Your Personal AI. Beyond Assistance.</sub>
</div>
