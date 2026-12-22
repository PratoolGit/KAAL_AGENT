import { useRef, useState } from 'react';
import {
  SystemRecognizer,
  startRecording,
  toWav16kBase64,
  type Recording,
} from './speech';
import { api } from '../api';

/**
 * Dictation for text fields. Uses the webview recognizer when it exists,
 * otherwise records and sends the clip to the local or cloud transcriber.
 */
export function useDictation(options: {
  deviceId?: string | null;
  onText: (text: string) => void;
  onError?: (message: string) => void;
}) {
  const [listening, setListening] = useState(false);
  const [level, setLevel] = useState(0);
  const recording = useRef<Recording | null>(null);
  const recognizer = useRef<SystemRecognizer | null>(null);
  const meter = useRef<number | null>(null);

  const clearMeter = () => {
    if (meter.current !== null) {
      window.clearInterval(meter.current);
      meter.current = null;
    }
  };

  const stop = async () => {
    clearMeter();
    setLevel(0);
    setListening(false);
    if (recognizer.current) {
      recognizer.current.stop();
      recognizer.current = null;
      return;
    }
    const active = recording.current;
    recording.current = null;
    if (!active) return;
    try {
      const blob = await active.stop();
      const audioBase64 = await toWav16kBase64(blob);
      const result = await api.post<{ text: string }>('/voice/transcribe', {
        audioBase64,
        mime: 'audio/wav',
      });
      const text = result.text.trim();
      if (text) options.onText(text);
      else options.onError?.('No speech was detected.');
    } catch (error) {
      options.onError?.((error as Error).message);
    }
  };

  const start = async () => {
    if (SystemRecognizer.available()) {
      const session = new SystemRecognizer();
      recognizer.current = session;
      setListening(true);
      session.start(
        {
          onFinal: (text) => options.onText(text),
          onError: (message) => options.onError?.(message),
          onEnd: () => {
            setListening(false);
            recognizer.current = null;
          },
        },
        'en-US',
      );
      return;
    }
    try {
      const active = await startRecording(options.deviceId ?? null);
      recording.current = active;
      setListening(true);
      clearMeter();
      meter.current = window.setInterval(() => setLevel(active.level()), 90);
    } catch (error) {
      setListening(false);
      options.onError?.(describe((error as Error)));
    }
  };

  const cancel = () => {
    clearMeter();
    setLevel(0);
    setListening(false);
    recognizer.current?.abort();
    recognizer.current = null;
    recording.current?.cancel();
    recording.current = null;
  };

  return { listening, level, start, stop, cancel, toggle: () => (listening ? void stop() : void start()) };
}

function describe(error: Error): string {
  if (error.name === 'NotAllowedError') {
    return 'Microphone access was blocked. Allow it in Windows Settings → Privacy → Microphone.';
  }
  if (error.name === 'NotFoundError') return 'No microphone was found.';
  return `Microphone unavailable: ${error.message}`;
}
