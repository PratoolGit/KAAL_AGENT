# KAAL voice controls

KAAL's first voice interface is implemented in the chat screen and is designed to work without an additional speech-provider API key.

## Modes

- **Voice input / push-to-talk:** activates speech recognition after the user presses the microphone control. A final transcript is inserted into the composer for review and editing; it is not sent automatically.
- **Live talk:** activates continuous speech recognition. Each final utterance is sent through the normal KAAL chat endpoint. KAAL reads the reply using a system voice and resumes listening for the next turn. Use **End live talk** to stop recognition and cancel speech output.
- **Read aloud:** assistant messages include a Listen control. The voice panel also provides a test phrase and an optional setting to read normal text-chat replies aloud automatically.

## Preferences

Speech language, system voice, speech rate, and automatic reply playback are stored in the current browser profile. Supported recognition language selections include English (India), Hindi (India), English (US), and English (UK). Actual available voices are supplied by the operating system or browser.

## Browser and privacy behaviour

- Microphone capture is initiated only from a user action. KAAL does not open the microphone automatically on page load.
- Speech recognition uses the browser's SpeechRecognition / webkitSpeechRecognition implementation when exposed. Browser vendors may process recognition audio through their speech service; this implementation does not upload microphone recordings to KAAL's API.
- Speech output uses the Web Speech speechSynthesis interface and installed system voices. No audio is uploaded for text-to-speech.
- Speech recognition availability varies by browser and embedded WebView. When it is unavailable, typed chat and speech playback remain available; the UI reports the limitation rather than silently pretending to listen.
- Live talk is half-duplex: KAAL pauses listening while it speaks a reply, then starts listening again. This avoids the assistant's own audio being immediately re-transcribed as user speech.
- This is a browser-native voice milestone, not yet a dedicated low-latency streaming audio model. It does not provide wake-word activation, full-duplex interruption, or server-side audio transcription.

## Troubleshooting

1. Use a current Chromium-based browser and allow microphone access for the KAAL origin.
2. Check that a microphone is selected and available in Windows privacy settings.
3. Install or enable a system speech voice if the voice selector is empty.
4. If speech recognition is not exposed inside the desktop WebView, use the browser version for voice input while continuing to use the desktop app for typed chat and TTS.
