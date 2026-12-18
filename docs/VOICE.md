# KAAL voice subsystem

KAAL uses a provider-adapter boundary rather than implementing browser audio directly in the chat component.

## Current provider

The default provider is Browser and system speech:

- Speech-to-text: Web Speech SpeechRecognition / webkitSpeechRecognition, where exposed by the browser or desktop WebView.
- Text-to-speech: Web Speech speechSynthesis with installed system voices.
- STT and TTS capabilities are detected independently. A browser can offer speech playback while speech recognition is unavailable.
- Microphone recognition starts only after an explicit user action.

The provider registry is the extension point for future streaming or native providers. Adapter contracts live in apps/web/src/voice/types.ts.

## Voice lifecycle

session-machine.ts defines deterministic transitions for push-to-talk and live talk. Live talk follows: listen, transcribe, send through the existing KAAL chat API, wait for the assistant response, speak the response, and resume listening while the live session remains active.

Recognition is stopped before output speech to reduce self-transcription. Stopping a session cancels recognition and speech playback and clears pending recognition restarts.

## Preferences and migration

Preferences are stored as one validated object in kaal-voice-preferences. The previous keys kaal-voice-language, kaal-voice-name, kaal-voice-rate, and kaal-auto-speak are read for backward compatibility and then migrated on the next preference save. Invalid or unavailable local storage falls back to safe defaults without blocking chat.

## Privacy and limitations

- No microphone is activated automatically at startup.
- Browser speech recognition may send audio to a vendor speech service. KAAL's own API does not receive raw microphone recordings from this adapter.
- Speech synthesis uses system voices; this adapter does not upload response text to a KAAL TTS endpoint.
- The browser adapter does not expose reliable microphone selection, native device routing, wake-word activation, guaranteed acoustic echo cancellation, true full-duplex interruption, or low-latency streaming audio.
- A future real-time provider can be registered without changing the chat endpoint or session state model. Provider credentials must remain server-side or in a separately approved secure client flow.

## Tests

npm test --workspace @kaal/web exercises preference validation/migration, the voice session state machine, and browser speech-provider capability detection, recognition event mapping, selected-voice application, and playback cancellation. These automated tests do not replace microphone and speaker testing on actual Windows hardware.
