import { useEffect, useState } from 'react';
import { api } from '../api';
import {
  SystemSpeaker,
  base64ToBlobUrl,
  detectCapabilities,
  stripMarkdownForSpeech,
} from './speech';

export type PlaybackState = 'idle' | 'loading' | 'speaking' | 'paused' | 'error';

export interface PlaybackSnapshot {
  state: PlaybackState;
  activeId: string | null;
  engine: string | null;
  error: string | null;
}

interface BackendSpeakResponse {
  mime?: string;
  audioBase64?: string;
  provider?: string;
  useSystemTts?: boolean;
  reason?: string;
}

type Listener = (snapshot: PlaybackSnapshot) => void;

/**
 * Singleton audio playback manager shared across Chat, Live Talk, and Settings.
 * Prevents overlapping audio, properly frees Blob URLs, and handles automatic
 * backend (OpenAI / Piper / Windows SAPI) <-> browser SpeechSynthesis fallback.
 */
class VoicePlayerController {
  private speaker = new SystemSpeaker();
  private audio: HTMLAudioElement | null = null;
  private blobUrl: string | null = null;
  private runId = 0;
  private listeners = new Set<Listener>();
  private snapshot: PlaybackSnapshot = {
    state: 'idle',
    activeId: null,
    engine: null,
    error: null,
  };

  getSnapshot(): PlaybackSnapshot {
    return this.snapshot;
  }

  subscribe(listener: Listener): () => void {
    this.listeners.add(listener);
    listener(this.snapshot);
    return () => {
      this.listeners.delete(listener);
    };
  }

  private emit(patch: Partial<PlaybackSnapshot>) {
    this.snapshot = { ...this.snapshot, ...patch };
    for (const listener of this.listeners) {
      listener(this.snapshot);
    }
  }

  private cleanupAudio() {
    if (this.audio) {
      this.audio.onended = null;
      this.audio.onerror = null;
      this.audio.pause();
      this.audio.src = '';
      this.audio = null;
    }
    if (this.blobUrl) {
      URL.revokeObjectURL(this.blobUrl);
      this.blobUrl = null;
    }
  }

  stop() {
    this.runId += 1;
    this.speaker.cancel();
    this.cleanupAudio();
    this.emit({ state: 'idle', activeId: null, engine: null, error: null });
  }

  pause() {
    if (this.snapshot.state !== 'speaking') return;
    if (this.audio) {
      this.audio.pause();
    } else {
      this.speaker.pause();
    }
    this.emit({ state: 'paused' });
  }

  resume() {
    if (this.snapshot.state !== 'paused') return;
    if (this.audio) {
      void this.audio.play().catch((err: Error) => {
        this.emit({ state: 'error', error: err.message });
      });
    } else {
      this.speaker.resume();
    }
    this.emit({ state: 'speaking' });
  }

  async speak(
    text: string,
    opts: {
      id?: string;
      ttsProvider?: string;
      voiceURI?: string | null;
      rate?: number;
      volume?: number;
    } = {},
  ): Promise<boolean> {
    const clean = stripMarkdownForSpeech(text);
    if (!clean) return false;

    this.stop();
    const myRun = this.runId;
    const activeId = opts.id ?? null;
    const preferBackend = opts.ttsProvider === 'openai-tts' || opts.ttsProvider === 'piper';
    const volume = Math.max(0, Math.min(1, opts.volume ?? 1));
    const rate = opts.rate ?? 1;

    this.emit({ state: 'loading', activeId, engine: null, error: null });

    // Helper: try backend synthesis (OpenAI -> Piper -> Windows SAPI).
    const tryBackend = async (forceLocal: boolean): Promise<boolean> => {
      try {
        const res = await api.post<BackendSpeakResponse>('/live/speak', {
          text: clean,
          voice: opts.voiceURI ?? undefined,
          rate,
          preferLocal: forceLocal || opts.ttsProvider === 'piper' || opts.ttsProvider === 'browser',
        });
        if (myRun !== this.runId) return false;
        if (res.useSystemTts || !res.audioBase64) return false;

        const url = base64ToBlobUrl(res.audioBase64, res.mime || 'audio/wav');
        this.blobUrl = url;
        const audio = new Audio(url);
        audio.volume = volume;
        this.audio = audio;
        this.emit({ state: 'speaking', engine: res.provider ?? 'backend-tts' });

        await new Promise<void>((resolve, reject) => {
          audio.onended = () => resolve();
          audio.onerror = () => reject(new Error('Audio decoding or playback failed.'));
          void audio.play().catch((err: Error) => reject(err));
        });
        if (myRun === this.runId) {
          this.cleanupAudio();
          this.emit({ state: 'idle', activeId: null, engine: null });
        }
        return true;
      } catch {
        this.cleanupAudio();
        return false;
      }
    };

    // Helper: try browser/webview SpeechSynthesis.
    const trySystem = async (): Promise<boolean> => {
      const caps = await detectCapabilities();
      if (myRun !== this.runId) return false;
      if (!caps.synthesis) return false;
      let failed = false;
      this.emit({ state: 'speaking', engine: 'system-voice' });
      await this.speaker.speak(clean, {
        voiceURI: opts.voiceURI,
        rate,
        volume,
        onError: (msg) => {
          failed = true;
          if (myRun === this.runId) {
            this.emit({ state: 'error', error: msg });
          }
        },
      });
      if (myRun === this.runId && !failed) {
        this.emit({ state: 'idle', activeId: null, engine: null });
      }
      return !failed;
    };

    // Respect provider preference while always falling back cleanly.
    const ok = preferBackend
      ? (await tryBackend(opts.ttsProvider === 'piper')) ||
        (myRun === this.runId && (await trySystem()))
      : (await trySystem()) || (myRun === this.runId && (await tryBackend(true)));

    if (!ok && myRun === this.runId) {
      this.emit({
        state: 'error',
        error:
          'No audio output engine could play this reply. Check system voices in Windows Settings, install Piper TTS, or add an OpenAI key.',
      });
    }
    return ok;
  }
}

export const voicePlayer = new VoicePlayerController();

export function useVoicePlayback(): PlaybackSnapshot {
  const [snap, setSnap] = useState<PlaybackSnapshot>(() => voicePlayer.getSnapshot());
  useEffect(() => voicePlayer.subscribe(setSnap), []);
  return snap;
}
