# Voice and Live Talk

Voice is a first-class input and output path in KAAL, and it is designed to work
with **no account and no API key** on Windows. Cloud speech stays optional.

## What runs where

| Piece | Runs in | Needs a key? |
| --- | --- | --- |
| Synthesis (speech out) | WebView2 `speechSynthesis`, backed by the installed Windows voices | no |
| Recognition via webview | `SpeechRecognition` inside WebView2, **only if the runtime exposes it** | no, but usually unavailable |
| Recognition via whisper.cpp | `kaal-voice::LocalWhisper` spawning a local `whisper-cli` | no |
| Recognition via OpenAI | `kaal-voice::providers::OpenAiWhisper` | yes |
| Synthesis via OpenAI | `kaal-voice::providers::OpenAiTts` | yes |

The webview is the only component that can see installed voices, so the UI asks
it and then tells the backend what it found:

```
GET /api/voice/status?systemTts=true&systemStt=false
```

The backend merges that answer with what it can probe itself (whisper binary,
model file, stored OpenAI key) and returns a provider list where each entry has
`available`, `requiresKey` and a human `detail`. **A provider is only ever
reported as available when it would really work.** A webview that reports no
voices makes the UI say "no system voices detected"; it never pretends.

### WebView2 reality check

WebView2 ships `speechSynthesis` (Windows SAPI/OneCore voices, fully offline) but
**does not** ship a speech recognizer. `SpeechRecognition` therefore exists in
Chrome/Edge browsers and in the Vite dev server, and is absent in the packaged
Tauri window. KAAL detects this at runtime and falls back to the local model.
This is the honest answer to "is free recognition possible in WebView2": not
through the browser API — use whisper.cpp.

## Free, offline recognition with whisper.cpp

1. Download a whisper.cpp build for Windows (for example the official
   `whisper-bin-x64` release) and keep `whisper-cli.exe` somewhere permanent.
2. Download a model such as `ggml-base.en.bin` (about 150 MB) or
   `ggml-small.en.bin` for accuracy.
3. Open **Settings → Voice** and fill in *Local Whisper binary* and *Local
   Whisper model*. Leave the binary empty to auto-detect `whisper-cli` on `PATH`.
4. Watch the banner under the fields — `GET /api/voice/local` re-probes and
   reports the exact reason when either file is missing. Models placed in
   `<data dir>/models` are found automatically.

Transcription calls the binary with `-m <model> -f <wav> -nt -otxt`, so audio is
written to a temporary WAV (16 kHz mono) and deleted afterwards. Nothing leaves
the machine.

## Modes

**Push to talk** — click the microphone, speak, click stop. The clip is encoded
as 16-bit 16 kHz WAV in the page and posted as base64. Works with every
recognizer.

**Live Talk** — continuous loop: listen → detect silence → transcribe → answer →
speak → listen again.

| Behaviour | Implementation |
| --- | --- |
| Speech detection | RMS level polled every 90 ms; speech above `0.045` opens an utterance |
| End of utterance | 1.15 s of silence after speech, hard cap 30 s |
| Barge-in | while KAAL speaks a second recorder watches the mic; `0.11` RMS sustained for 620 ms after a 650 ms grace window cancels playback and hands the audio to a new turn |
| Echo | `echoCancellation`, `noiseSuppression`, `autoGainControl` requested on the capture stream |
| Recovery | a failed turn clears the loop and shows the provider error instead of spinning |
| Devices | `enumerateDevices` after permission; the chosen `inputDevice` is used for capture |

Interrupting while KAAL speaks cancels synthesis (webview or audio element),
drops the pending turn token, and stops the recorder.

## Settings

All voice preferences are part of `AppSettings` and live in SQLite, so they
survive restarts and upgrades:

| Field | Meaning | Clamp |
| --- | --- | --- |
| `sttProvider` | `browser`, `local-whisper`, `openai-whisper` | — |
| `ttsProvider` | `browser`, `openai-tts` | — |
| `ttsVoice` | `voiceURI` from the webview | — |
| `speechRate` | playback speed | 0.5–2.0 |
| `volume` | playback volume | 0.0–1.0 |
| `autoSpeak` | read chat replies aloud | — |
| `bargeIn`, `handsFree`, `pushToTalk` | mode switches | — |
| `wakeWord` | trimmed, lowercased, empty → none | — |
| `localSttBinary`, `localSttModel` | paths; empty → auto-detect | — |
| `inputDevice` | capture device id | — |

`PATCH /api/settings {"voice": {...}}` merges, normalizes and persists; the UI
re-reads the bootstrap payload so the controls always show stored values.

## Endpoints

| Route | Purpose |
| --- | --- |
| `GET /api/voice/status` | merge webview flags, local probe and key state into a provider list |
| `GET /api/voice/local` | re-probe whisper.cpp and report the models folder |
| `POST /api/voice/transcribe` | `{audioBase64, mime?, provider?}` → `{text, provider}` |
| `POST /api/voice/synthesize` | `{text, voice?, rate?}` → `{mime, audioBase64}` (cloud voice) |
| `POST /api/live/speak` | same as synthesize, used by Live Talk and spoken chat replies |
| `POST /api/live/respond` | `{text}` → `{answer}` for a spoken turn |

`provider: "auto"` prefers `local-whisper`, then `openai-whisper`, and returns a
`not_configured` error naming both options when neither exists. The webview
recognizer is deliberately **not** offered as a server provider: it only exists
inside the window.

## Tests

- `crates/kaal-voice` — WAV fixtures, subtitle/timestamp stripping, provider
  request shaping against a stub transport, capability honesty.
- `apps/api/tests/voice.rs` — real router: capability reporting, provider
  selection, rejection of the window provider, base64 and empty-audio errors,
  settings clamping and round-trip, token enforcement.
- `apps/web/src/voice/speech.test.ts` — WAV encoding, voice ordering, speaker
  behaviour with and without installed voices.

Manual checklist on Windows:

1. Settings → Voice shows at least one installed voice; **Test voice** speaks.
2. **Test mic** fills the level bar and reports success.
3. Push to talk: speak a sentence, the transcript appears, the answer is spoken.
4. Live Talk: speak, stop, hear the answer, then interrupt mid-sentence.
5. Restart KAAL: the selected voice, rate, volume and mode are unchanged.

## Known limitations

- The webview recognizer is unavailable in WebView2; free recognition needs
  whisper.cpp installed by the user.
- Barge-in is level-based, not echo-cancelled against KAAL's own output. Loud
  speakers close to the microphone can trigger it; a headset does not.
- Windows voices cannot be routed to a specific output device from the webview;
  the OS default output is used.
- Cloud transcription uploads the clip to the configured provider — the UI says
  so before the first request.
