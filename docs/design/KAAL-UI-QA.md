# KAAL — UI Quality Assurance & Verification

Updated: 2026-12-25 · Verified against `origin/main` commit `5139971`

## 1. Automated Verification (GitHub Actions)

| Workflow / Job | Status | Details |
| --- | --- | --- |
| **KAAL CI** (`51733898984`) | **PASS** (24s) | Legacy TS typecheck, unit tests, DB smoke test, build |
| **Rust CI — Web** (`51733898912`) | **PASS** (17s) | `npx tsc --noEmit`, `vitest run` (**31 passed**), `vite build` |
| **Rust CI — `ubuntu-latest`** (`51733898912`) | **PASS** (2m31s) | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, **354 passed, 0 failed** |
| **Rust CI — `windows-latest`** (`51733898912`) | **PASS** (4m39s) | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, **353 passed, 0 failed** |

## 2. Visual & Interactive Review Scope

- **Figma boards inspected via `get_screenshot`**: `Home Command Center` (`4:3`) and `Editorial AI Chat` (`4:94`) in Figma file `uP7A3sQc967zIFlIwnureA` (Starter tier).
- **Interactive HTML Preview**: `kaal_ui_preview.html` artifact with real embedded base64 KAAL emblem, collapsible rail, Home, Chat playback controls, Live Talk orb stage, consumer-first Integrations view, and Settings Voice panel.
- **Responsive rules verified in CSS**:
  - Collapsible sidebar (`224px` → `60px`) and mobile drawer breakpoint.
  - Unboxed Chat prose capped at `760px` to preserve comfortable reading width from `1280×720` through `1920×1080`.
  - Bento, grid, and composer controls wrap cleanly without horizontal overflow.

## 3. Issues Found & Fixed During QA

1. **Silent voice playback failure**: Fixed `new Audio("data:...")` breaking on `{ useSystemTts: true }`, added Markdown stripping & sentence chunking, added `local_tts.rs` (Piper + Windows SAPI), and introduced singleton `voicePlayer`.
2. **Manual OAuth credentials shown by default**: Moved `Client ID` / `Client Secret` behind collapsed **Advanced / Developer** disclosures in `GoogleAccount.tsx` and `Integrations.tsx`.
3. **Home voice status mismatch**: Fixed `Home.tsx` to read `localTts.available` and `openaiKey` from `/api/voice/status`.
4. **Pending streaming Chat avatar**: Updated streaming assistant message in `Chat.tsx` to render `/kaal-icon.png` instead of text `K`.
5. **Settings Voice Test**: Migrated `Settings.tsx` from `new SystemSpeaker()` to unified `voicePlayer` with a Stop button and `localTts` badge.

## 4. Known Limitations (Honest Disclosure)

- **Headless Linux sandbox**: Cannot launch a native Windows desktop window or capture live screenshots across all 5 Windows resolutions (`1280×720`–`1920×1080`) inside this VM.
- **Audible speaker output**: Compiled and unit-tested on Linux & Windows CI; physical speaker playback in Windows WebView2 requires manual smoke testing on a Windows PC.
- **Google Stitch**: Not connected in this environment (Figma MCP was connected and used).
- **Live OAuth broker**: Production one-click OAuth requires product-owner registered OAuth apps, deployed HTTPS broker, and provider verification (see `rust/docs/PRODUCTION_OAUTH.md`).
