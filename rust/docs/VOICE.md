# Voice and Live Talk

## Two paths

1. **Browser speech (zero config)** — the webview `SpeechRecognition` transcribes and
   `speechSynthesis` speaks. Shown in the UI as the `browser` provider.
2. **Provider speech (needs a key)** — `kaal-voice` calls OpenAI-compatible
   `/audio/transcriptions` (Whisper) and `/audio/speech` (TTS).

## Pipeline

```
mic → VAD → recorder → POST /api/voice/transcribe → text
text → /api/chat (SSE) → sentence chunks → POST /api/voice/synthesize → playback
```

`kaal-realtime` owns the state machine (`idle → listening → thinking → speaking`), VAD
gating (energy RMS with speech and hangover frames), barge-in (grace period plus echo
cancellation) and interruption.

## Endpoints

| Route | Purpose |
| --- | --- |
| `GET /api/voice/status` | configured providers and voices |
| `POST /api/voice/transcribe` | multipart audio → text |
| `POST /api/voice/synthesize` | text + voice → audio bytes |

## Honesty rules

- Without a speech provider the UI shows "speech not configured" and disables the mic.
- Microphone permission is requested explicitly before recording.
- Speaker selection is delegated to Windows: Web Speech cannot target an output device.
