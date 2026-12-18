# KAAL voice subsystem

KAAL keeps voice behind a provider-adapter boundary. Chat components never talk to
browser audio APIs directly, and a new provider can be added without changing the
chat endpoint or the session state model.

## Modules

| File | Responsibility |
|---|---|
| `apps/web/src/voice/types.ts` | Provider, streaming, device, preference, and error contracts |
| `apps/web/src/voice/browser-provider.ts` | Web Speech recognition and system speech synthesis adapter |
| `apps/web/src/voice/registry.ts` | Provider registration and capability summaries |
| `apps/web/src/voice/session-machine.ts` | Deterministic idle/listening/thinking/speaking/transcribed transitions |
| `apps/web/src/voice/conversation.ts` | One voice turn: request timeout, retry with backoff, cancellation, playback |
| `apps/web/src/voice/vad.ts` | Energy-based voice activity detection over audio frames |
| `apps/web/src/voice/audio.ts` | Microphone monitor for barge-in, device discovery, permission request |
| `apps/web/src/voice/desktop-devices.ts` | Tauri shell device inventory, runtime detection, payload validation |
| `apps/web/src/voice/streaming.ts` | Incremental transcript assembly and duplicate suppression |
| `apps/web/src/voice/preferences.ts` | Validated persistence and migration of voice settings |
| `apps/web/src/voice/useVoiceControls.ts` | React binding: session, preferences, devices, live turns |

## Current provider

The default provider is Browser and system speech:

- Speech-to-text: `SpeechRecognition` / `webkitSpeechRecognition`, where the browser
  or desktop WebView exposes it.
- Text-to-speech: `speechSynthesis` with installed system voices.
- STT and TTS capabilities are detected independently, so a browser can offer
  playback while recognition is unavailable.
- Microphone recognition starts only after an explicit user action.

The registry is the extension point for streaming or native providers. A second
provider becomes selectable in the voice card as soon as it is registered and
reports its capabilities.

Providers are resolved per capability. If the selected provider cannot capture
speech, the registry falls back to the first registered provider that can, and the
voice card reports "Fallback provider active". Speech output resolves independently,
so a provider without synthesis does not disable recognition. When nothing can serve
a capability the selected provider is kept and the UI reports it as unavailable.

## Session lifecycle

Live talk follows: listen, transcribe, send through the existing KAAL chat API,
wait for the assistant reply, speak it, then resume listening while the session
remains active. Push-to-talk captures one utterance into the message box for review.

Recognition stops before output speech to reduce self-transcription. Ending a
session cancels recognition, playback, barge-in monitoring, and any in-flight turn.

## Turn orchestration

`conversation.ts` wraps one assistant turn:

- A hard per-attempt timeout (default 45 s) aborts the request.
- Transient failures retry with exponential backoff (default two attempts).
- Cancellation aborts the HTTP request through `AbortSignal` and stops playback.
- The controller never starts a second turn while one is active.
- Failures in live mode return the session to listening instead of ending it.

Retries are bounded and apply only to timeout, network, and provider errors.

## Voice activity and barge-in

`vad.ts` computes root-mean-square amplitude per frame and reports `speech-start`,
`speech`, `speech-end`, or `silence` using a threshold, a minimum number of
consecutive loud frames, and a silence hangover window. It is pure logic and
independent of any audio API.

Barge-in is opt-in. When enabled, KAAL opens a separate microphone stream with echo
cancellation, noise suppression, and automatic gain control after playback starts,
waits 700 ms so the beginning of its own voice is not mistaken for an interruption,
and requires eight consecutive loud frames before it stops speaking and resumes
listening. This is best-effort: it depends on browser echo cancellation and does not
guarantee full-duplex interruption.

## Devices and permissions

`listAudioDevices` enumerates inputs and outputs without prompting. Labels remain
generic until microphone permission is granted, which the "Allow microphone" action
requests and immediately releases. Microphone selection currently affects the
barge-in monitor; browser speech recognition always uses the system default input.
Speaker routing stays with the operating system, so the speaker selector is shown
disabled rather than implying a capability the browser does not provide.

## Native Windows device discovery

When KAAL runs inside the Tauri desktop shell, `desktop-devices.ts` calls the
`list_audio_devices` command. The Rust command enumerates WASAPI inputs and outputs
through `cpal`, reports the host name, and marks the default devices. Enumeration is
read-only and returns empty lists when no audio hardware is present, so the voice
settings still open on a machine without devices. Outside the desktop app the command
is never invoked and the browser device list is used unchanged.

This milestone adds discovery only. Capture still goes through the browser adapter,
and native device identifiers are not yet used to route audio. Native capture and
routing is the next step and requires Windows hardware testing.

## Preferences

One validated object is stored in `kaal-voice-preferences`: language, system voice,
speaking rate, automatic playback, provider, barge-in, microphone, and speaker. The
previous individual keys (`kaal-voice-language`, `kaal-voice-name`,
`kaal-voice-rate`, `kaal-auto-speak`) are migrated on the next save. Invalid or
unavailable storage falls back to safe defaults without blocking chat.

## Streaming provider contracts

`types.ts` defines `StreamingSpeechToTextProvider` (`startStream` with partial and
final callbacks) and `StreamingTextToSpeechProvider` (`enqueue` and `flush`), and the
registry reports streaming support per provider. These are extension contracts only:
no streaming STT or TTS provider ships with KAAL, so the browser provider reports
`streamingStt: false` and `streamingTts: false`. A real provider needs server-side or
separately approved client credentials and must be added behind the same registry.

## Privacy and limitations

- No microphone is activated automatically at startup.
- Browser speech recognition may send audio to a vendor speech service. KAAL's API
  does not receive raw microphone recordings from this adapter.
- Speech synthesis uses system voices; response text is not uploaded to a KAAL TTS
  endpoint.
- The browser adapter does not provide reliable microphone selection for recognition,
  native device routing, wake-word activation, guaranteed acoustic echo cancellation,
  or low-latency streaming audio.
- Barge-in monitoring opens a microphone stream during playback only while the option
  is enabled.

## Tests

`npm test --workspace @kaal/web` covers:

- Preference validation, migration, provider/device fields, and storage failures.
- Session transitions including barge-in, turn cancellation, and unsupported states.
- Browser provider capability detection, recognition event mapping, selected-voice
  application, and playback cancellation.
- Voice activity detection thresholds, hangover, and reset behaviour.
- Microphone monitor start/stop, speech events, permission denial, and device
  enumeration with injected fakes.
- Transcript assembly, partial replacement, duplicate finals, and whitespace.
- Desktop runtime detection, native device normalization, and command failure or
  malformed-payload handling.
- Turn controller success, timeout, retry, cancellation during request and playback,
  playback failure, and disposal.
- Capability-aware provider resolution and fallback order.
- Hook behaviour in a jsdom DOM: live session start, finalized transcript through the
  request to spoken reply, cancellation, provider fallback, and push-to-talk capture.

These are automated tests with fake audio and media-device objects. They do not
replace microphone, speaker, and echo-cancellation testing on real Windows hardware.
