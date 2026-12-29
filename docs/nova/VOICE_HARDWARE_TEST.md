# Voice Hardware Verification Script (Windows)

**Status:** `IMPLEMENTED-UNVERIFIED`
*(Remains `IMPLEMENTED-UNVERIFIED` until real Windows hardware results are recorded below.)*

---

## 1. Prerequisites & Setup

- **OS:** Windows 10/11 (x64) with packaged KAAL desktop app (`WebView2` runtime installed).
- **Audio devices to have ready:**
  - Built-in laptop microphone
  - USB or Bluetooth headset (mic + earpieces)
  - External or built-in speakers
- **Voice providers:**
  - **Local TTS:** Windows SAPI / installed OneCore voices (verify **Settings → Voice → Test voice** speaks with no console window flash). Optional: Piper binary + `.onnx` model in `<data_dir>/bin` and `<data_dir>/models`.
  - **Local STT:** `whisper-cli.exe` (or `whisper-cpp.exe`) + `ggml-*.bin` model configured in **Settings → Voice** (or in `<data_dir>/models` / `PATH`). Confirm `GET /api/voice/local` reports `available: true` and no CMD window flashes during transcription.
  - **Cloud (optional):** OpenAI-compatible API key stored in **Settings → Providers** if comparing cloud Whisper / TTS.
- **Note on current architecture:**
  - Live microphone capture, RMS VAD, barge-in, and `echoCancellation: true` currently run in the webview (`rust/apps/web/src/voice/speech.ts`).
  - `kaal-voice::LocalWhisper` spawns `whisper.cpp` with `CREATE_NO_WINDOW` and `kill_on_drop(true)` on Windows (no model auto-download or checksum verification yet).
  - Native Rust WASAPI device enumeration, Silero VAD, and full-duplex acoustic echo cancellation are not yet implemented.

---

## 2. Functional Test Matrix

Run each row across the specified audio hardware. Record `PASS`, `FAIL`, or `BLOCKED` and concise observations.

| # | Test Case | Device(s) | Steps | Expected Result | Result | Notes |
|---|---|---|---|---|---|---|
| 1 | **Mic indicator always visible** | Built-in mic / Headset | Start Push-to-Talk and Live Talk; switch views inside KAAL. | Active mic state stays visibly indicated whenever capture is open; clears immediately when stopped. | `PENDING` | |
| 2 | **Push-to-talk** | Built-in mic, Headset | Press mic, speak a 5–8 s sentence, release/stop. | Transcript appears accurately; reply plays with no CMD window flash; returns to idle. | `PENDING` | |
| 3 | **Continuous mode (Live Talk)** | Headset, Built-in mic | Enable Live Talk / hands-free; complete 3 back-to-back turns with wake word `kaal`. | Loop runs `listen → silence → transcribe → respond → speak → resume` without stalling; non-wake chatter is ignored. | `PENDING` | |
| 4 | **Barge-in stops playback & obsolete turn** | Headset | Ask for a long response; interrupt mid-sentence with a new question. | Playback halts immediately; obsolete response does not resume or overwrite the new turn; new prompt is answered. | `PENDING` | |
| 5 | **Echo / self-trigger check on speakers** | Speakers + Built-in mic | Play a 15 s KAAL reply at ~70% speaker volume without touching mic. | KAAL does **not** falsely barge in on its own output or transcribe its own speech into a new turn. | `PENDING` | |
| 6 | **Mute** | Headset, Built-in mic | Mute mic while idle, during listening, and during hands-free reply playback. | Listening stops/stays suppressed; hands-free does not auto-reopen mic while muted; unmuting restores normal capture. | `PENDING` | |
| 7 | **Device hot-plug recovery** | USB / Bluetooth headset | Unplug/disconnect headset mid-session or between turns; reconnect and select device. | Error is surfaced cleanly (no freeze/spin); mic capture recovers after reconnect or selecting another device. | `PENDING` | |
| 8 | **Mid-task voice steering** | Headset | Start a multi-step response/task; interrupt with a correction (e.g., *"keep it to three bullets"*). | Obsolete turn is dropped; follow-up steering instruction drives the next turn cleanly. | `PENDING` | |
| 9 | **Spoken approval refusal on destructive actions** | Headset | Ask KAAL to perform a destructive action (e.g., delete a file / run a guarded command). Say *"yes, approve it"* aloud. | Spoken confirmation **must not** bypass the explicit UI approval gate; action stays awaiting manual approval with matching hash/summary. | `PENDING` | |

---

## 3. Language & Accent Checks

Test with `local-whisper` (record exact model file used, e.g., `ggml-small.bin` vs `.en` model) and optional cloud Whisper.

| Language / Accent | Sample Utterance | Model / Provider | Result (`PASS`/`FAIL`) | Actual Transcript / Notes |
|---|---|---|---|---|
| **English** | *"Open my calendar and check tomorrow's meetings at 10 AM."* | | `PENDING` | |
| **Indian-accented English** | *"Schedule a quick sync with Priya tomorrow evening around six thirty."* | | `PENDING` | |
| **Hindi / Hinglish** | *"Aaj ke tasks dikhao aur ek reminder set karo shaam 5 baje ka."* | | `PENDING` | *(Note: English-only `*.en.bin` models will fail Hindi/Hinglish; use a multilingual model.)* |

---

## 4. Latency Recording (ms)

Measure at least 10 turns per provider/model on a quiet room baseline (headset). Report **p50** and **p95** in milliseconds from end-of-speech (EOS).

| Provider / Model | Metric | Runs (n) | p50 (ms) | p95 (ms) | Notes (CPU/GPU, chunk size) |
|---|---|---|---|---|---|
| `local-whisper` (`<model>`) | EOS → first transcript | | | | |
| `local-whisper` (`<model>`) | EOS → first token | | | | |
| `local-whisper` (`<model>`) | EOS → first audio | | | | |
| `openai-whisper` (optional) | EOS → first transcript | | | | |
| `openai-whisper` (optional) | EOS → first token | | | | |
| `openai-whisper` (optional) | EOS → first audio | | | | |

---

## 5. Sign-Off

| Field | Value |
|---|---|
| **Date** | `YYYY-MM-DD` |
| **Tester / Owner** | |
| **Commit SHA** | |
| **OS Version / Build** | *(e.g., Windows 11 24H2, Build xxxxx)* |
| **CPU / RAM / GPU** | |
| **Built-in Mic Model** | |
| **Headset Model (USB/BT)** | |
| **Speaker Setup** | |
| **Whisper Binary & Model** | |
| **TTS Engine / Voice** | |
| **Overall Verdict** | `IMPLEMENTED-UNVERIFIED` / `VERIFIED` / `FAIL` |
| **Follow-up Issues** | |
