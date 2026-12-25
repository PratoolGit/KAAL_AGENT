/**
 * Voice capability & synthesis layer.
 *
 * Speech synthesis strips Markdown, splits long text into natural sentence chunks
 * (preventing Chromium/WebView2 silent truncation), pins utterances against GC,
 * resumes paused speech engines, and supports reliable Blob-URL audio playback
 * with zero memory leaks.
 */

export interface VoiceCapabilities {
  /** `speechSynthesis` exists and can list at least one voice. */
  synthesis: boolean;
  /** The webview exposes a recognizer (Edge/Chrome, not WebView2). */
  recognition: boolean;
  /** Installed voices, local ones first. */
  voices: SpeechSynthesisVoice[];
  /** Explains a missing capability in plain language. */
  notes: string[];
}

interface RecognitionEventLike {
  resultIndex: number;
  results: {
    length: number;
    [index: number]: { isFinal: boolean; 0: { transcript: string } };
  };
}

interface RecognitionLike {
  lang: string;
  continuous: boolean;
  interimResults: boolean;
  maxAlternatives: number;
  onresult: ((event: RecognitionEventLike) => void) | null;
  onerror: ((event: { error?: string; message?: string }) => void) | null;
  onend: (() => void) | null;
  onstart: (() => void) | null;
  start(): void;
  stop(): void;
  abort(): void;
}

type RecognitionCtor = new () => RecognitionLike;

function recognitionCtor(): RecognitionCtor | null {
  const scope = window as unknown as {
    SpeechRecognition?: RecognitionCtor;
    webkitSpeechRecognition?: RecognitionCtor;
  };
  return scope.SpeechRecognition ?? scope.webkitSpeechRecognition ?? null;
}

export function hasSynthesis(): boolean {
  return typeof window !== 'undefined' && 'speechSynthesis' in window;
}

export function hasRecognition(): boolean {
  return recognitionCtor() !== null;
}

/** Convert Markdown prose to clean speakable text so TTS sounds natural. */
export function stripMarkdownForSpeech(raw: string): string {
  return raw
    .replace(/```[\s\S]*?```/g, ' Code block omitted. ')
    .replace(/`([^`]+)`/g, '$1')
    .replace(/!\[([^\]]*)\]\([^)]+\)/g, '$1')
    .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
    .replace(/https?:\/\/\S+/g, ' link ')
    .replace(/^#{1,6}\s+/gm, '')
    .replace(/^\s*[-*•>]\s+/gm, '')
    .replace(/(\*\*|__|\*|_|~~)/g, '')
    .replace(/\|/g, ' ')
    .replace(/\s{2,}/g, ' ')
    .trim();
}

/** Split long text into natural sentence chunks under Chromium's silent-drop cap. */
export function splitIntoSpeechChunks(text: string, maxLen = 190): string[] {
  const cleaned = text.trim();
  if (!cleaned) return [];
  if (cleaned.length <= maxLen) return [cleaned];

  const sentences = cleaned.match(/[^.!?\n]+[.!?\n]*/g) ?? [cleaned];
  const chunks: string[] = [];
  let current = '';

  for (const rawSentence of sentences) {
    const sentence = rawSentence.trim();
    if (!sentence) continue;
    if ((current ? `${current} ${sentence}` : sentence).length <= maxLen) {
      current = current ? `${current} ${sentence}` : sentence;
      continue;
    }
    if (current) {
      chunks.push(current);
      current = '';
    }
    if (sentence.length <= maxLen) {
      current = sentence;
    } else {
      // Split overly long sentence on word boundaries.
      const words = sentence.split(/\s+/);
      let part = '';
      for (const word of words) {
        if ((part ? `${part} ${word}` : word).length <= maxLen) {
          part = part ? `${part} ${word}` : word;
        } else {
          if (part) chunks.push(part);
          part = word;
        }
      }
      if (part) current = part;
    }
  }
  if (current) chunks.push(current);
  return chunks;
}

/**
 * Voices load asynchronously in Chromium; resolve once they arrive or after a
 * short timeout so the UI never hangs waiting for an empty list.
 */
export function loadVoices(timeoutMs = 1500): Promise<SpeechSynthesisVoice[]> {
  if (!hasSynthesis()) return Promise.resolve([]);
  const existing = window.speechSynthesis.getVoices();
  if (existing.length > 0) return Promise.resolve(sortVoices(existing));
  return new Promise((resolve) => {
    let settled = false;
    const finish = () => {
      if (settled) return;
      settled = true;
      window.speechSynthesis.removeEventListener('voiceschanged', finish);
      resolve(sortVoices(window.speechSynthesis.getVoices()));
    };
    window.speechSynthesis.addEventListener('voiceschanged', finish);
    window.setTimeout(finish, timeoutMs);
  });
}

/** Local voices first, then by name, so the Windows voices are easy to find. */
function sortVoices(voices: SpeechSynthesisVoice[]): SpeechSynthesisVoice[] {
  return [...voices].sort((a, b) => {
    if (a.localService !== b.localService) return a.localService ? -1 : 1;
    return a.name.localeCompare(b.name);
  });
}

export async function detectCapabilities(): Promise<VoiceCapabilities> {
  const notes: string[] = [];
  const synthesis = hasSynthesis();
  const voices = synthesis ? await loadVoices() : [];
  const recognition = hasRecognition();
  if (!synthesis) {
    notes.push(
      'This webview does not expose browser speech synthesis; KAAL will use its local backend synthesizer when available.',
    );
  } else if (voices.length === 0) {
    notes.push(
      'No browser speech voices were listed. KAAL will fall back to Windows SAPI or Piper TTS if available.',
    );
  }
  if (!recognition) {
    notes.push(
      'The bundled WebView2 has no speech recognizer. Use a local Whisper model or an OpenAI key to talk.',
    );
  }
  return {
    synthesis: synthesis && voices.length > 0,
    recognition,
    voices,
    notes,
  };
}

export interface SpeakOptions {
  voiceURI?: string | null;
  rate?: number;
  volume?: number;
  onStart?: () => void;
  onEnd?: () => void;
  onError?: (message: string) => void;
}

export class SystemSpeaker {
  private current: SpeechSynthesisUtterance | null = null;
  private cancelled = false;
  private activeRun = 0;

  get speaking(): boolean {
    return this.current !== null;
  }

  /** Speak text in reliable sentence-sized chunks and resolve when done or cancelled. */
  async speak(text: string, options: SpeakOptions = {}): Promise<void> {
    const clean = stripMarkdownForSpeech(text);
    if (!hasSynthesis() || !clean) {
      options.onEnd?.();
      return;
    }
    const synth = window.speechSynthesis;
    const wasActive = this.current !== null || Boolean(synth.speaking);
    this.cancel();
    this.cancelled = false;
    const runId = ++this.activeRun;

    // WebView2/Chrome silently drops an utterance queued synchronously right after cancel().
    if (wasActive) {
      await new Promise((r) => window.setTimeout(r, 40));
      if (this.cancelled || runId !== this.activeRun) return;
    }

    const chunks = splitIntoSpeechChunks(clean);
    const voices = synth.getVoices();
    const selected =
      (options.voiceURI ? voices.find((v) => v.voiceURI === options.voiceURI) : undefined) ??
      voices.find((v) => v.localService && v.lang?.toLowerCase().startsWith('en')) ??
      voices.find((v) => v.lang?.toLowerCase().startsWith('en')) ??
      voices[0];

    let started = false;
    for (const chunk of chunks) {
      if (this.cancelled || runId !== this.activeRun) break;
      await this.speakChunk(chunk, selected, options, () => {
        if (!started) {
          started = true;
          options.onStart?.();
        }
      });
    }
    if (runId === this.activeRun) {
      this.current = null;
      options.onEnd?.();
    }
  }

  private speakChunk(
    chunk: string,
    voice: SpeechSynthesisVoice | undefined,
    options: SpeakOptions,
    onFirstStart: () => void,
  ): Promise<void> {
    return new Promise<void>((resolve) => {
      const synth = window.speechSynthesis;
      const utterance = new SpeechSynthesisUtterance(chunk);
      if (voice) utterance.voice = voice;
      utterance.rate = clamp(options.rate ?? 1, 0.5, 2);
      utterance.volume = clamp(options.volume ?? 1, 0, 1);

      let settled = false;
      let guard = 0;
      const done = (errorMessage?: string) => {
        if (settled) return;
        settled = true;
        window.clearTimeout(guard);
        if (this.current === utterance) this.current = null;
        if (errorMessage && !this.cancelled) options.onError?.(errorMessage);
        resolve();
      };

      utterance.onstart = onFirstStart;
      utterance.onend = () => done();
      utterance.onerror = (event: SpeechSynthesisErrorEvent | Event) => {
        const code = 'error' in event ? String(event.error ?? '') : '';
        if (code === 'interrupted' || code === 'canceled') {
          done();
        } else {
          done(code ? `Browser speech error: ${code}` : 'Browser speech playback failed.');
        }
      };

      this.current = utterance;
      try {
        synth.resume?.();
        synth.speak(utterance);
      } catch (err) {
        done((err as Error).message || 'Speech synthesis threw an error.');
        return;
      }

      // Guard against dropped end events on very short utterances.
      guard = window.setTimeout(() => {
        if (this.current === utterance && !synth.speaking && !synth.paused) {
          done();
        }
      }, Math.max(4500, chunk.length * 110));
    });
  }

  pause() {
    if (hasSynthesis()) window.speechSynthesis.pause?.();
  }

  resume() {
    if (hasSynthesis()) window.speechSynthesis.resume?.();
  }

  cancel() {
    this.cancelled = true;
    this.activeRun += 1;
    this.current = null;
    if (hasSynthesis()) window.speechSynthesis.cancel();
  }

  get wasCancelled(): boolean {
    return this.cancelled;
  }
}

/** Decode base64 audio bytes into an object URL (safer than giant data URIs). */
export function base64ToBlobUrl(base64: string, mime: string): string {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  const blob = new Blob([bytes], { type: mime || 'audio/wav' });
  return URL.createObjectURL(blob);
}

export interface RecognitionHandlers {
  onPartial?: (text: string) => void;
  onFinal: (text: string) => void;
  onError?: (message: string) => void;
  onEnd?: () => void;
  onSpeechStart?: () => void;
}

/** A single browser-recognizer session (Chrome/Edge only). */
export class SystemRecognizer {
  private recognition: RecognitionLike | null = null;
  private finalText = '';
  private stopped = false;

  static available(): boolean {
    return hasRecognition();
  }

  start(handlers: RecognitionHandlers, language = 'en-US') {
    const Ctor = recognitionCtor();
    if (!Ctor) {
      handlers.onError?.(
        'This webview cannot recognize speech. Install a local Whisper model or add an OpenAI key.',
      );
      handlers.onEnd?.();
      return;
    }
    const recognition = new Ctor();
    recognition.lang = language;
    recognition.continuous = true;
    recognition.interimResults = true;
    recognition.maxAlternatives = 1;
    this.recognition = recognition;
    this.finalText = '';
    this.stopped = false;

    recognition.onstart = () => handlers.onSpeechStart?.();
    recognition.onresult = (event) => {
      let interim = '';
      for (let index = event.resultIndex; index < event.results.length; index += 1) {
        const result = event.results[index];
        if (!result) continue;
        const transcript = result[0]?.transcript ?? '';
        if (result.isFinal) this.finalText += `${transcript} `;
        else interim += transcript;
      }
      if (interim) handlers.onPartial?.(interim);
    };
    recognition.onerror = (event) => {
      if (event.error === 'no-speech' || event.error === 'aborted') return;
      handlers.onError?.(describeRecognitionError(event.error));
    };
    recognition.onend = () => {
      this.recognition = null;
      const text = this.finalText.trim();
      if (!this.stopped && text) handlers.onFinal(text);
      handlers.onEnd?.();
    };
    try {
      recognition.start();
    } catch (error) {
      handlers.onError?.((error as Error).message);
      handlers.onEnd?.();
    }
  }

  stop() {
    this.stopped = true;
    this.recognition?.stop();
  }

  abort() {
    this.stopped = true;
    this.recognition?.abort();
    this.recognition = null;
  }
}

function describeRecognitionError(code?: string): string {
  switch (code) {
    case 'not-allowed':
    case 'service-not-allowed':
      return 'Microphone access was denied. Allow it in Windows Settings → Privacy → Microphone.';
    case 'network':
      return 'The speech service could not be reached.';
    case 'audio-capture':
      return 'No microphone was found. Plug one in or pick another input device.';
    default:
      return `Speech recognition failed${code ? ` (${code})` : ''}.`;
  }
}

export interface Recording {
  stop: () => Promise<Blob>;
  cancel: () => void;
  level: () => number;
  mimeType: string;
}

/** Records microphone audio and exposes a live RMS level for the meter. */
export async function startRecording(deviceId?: string | null): Promise<Recording> {
  const stream = await navigator.mediaDevices.getUserMedia({
    audio: {
      ...(deviceId ? { deviceId: { exact: deviceId } } : {}),
      echoCancellation: true,
      noiseSuppression: true,
      autoGainControl: true,
    },
  });
  const recorder = new MediaRecorder(stream);
  const chunks: Blob[] = [];
  recorder.ondataavailable = (event) => {
    if (event.data.size > 0) chunks.push(event.data);
  };
  const context = new AudioContext();
  const analyser = context.createAnalyser();
  analyser.fftSize = 512;
  context.createMediaStreamSource(stream).connect(analyser);
  const buffer = new Uint8Array(analyser.fftSize);
  recorder.start(200);

  const stopTracks = () => {
    stream.getTracks().forEach((track) => track.stop());
    void context.close();
  };

  return {
    mimeType: recorder.mimeType || 'audio/webm',
    level: () => {
      analyser.getByteTimeDomainData(buffer);
      let sum = 0;
      for (const value of buffer) {
        const centered = (value - 128) / 128;
        sum += centered * centered;
      }
      return Math.sqrt(sum / buffer.length);
    },
    stop: () =>
      new Promise<Blob>((resolve) => {
        const finish = () => {
          stopTracks();
          resolve(new Blob(chunks, { type: recorder.mimeType || 'audio/webm' }));
        };
        recorder.onstop = finish;
        if (recorder.state === 'inactive') {
          finish();
          return;
        }
        recorder.stop();
      }),
    cancel: () => {
      try {
        recorder.stop();
      } catch {
        /* already stopped */
      }
      stopTracks();
    },
  };
}

/**
 * Decode any browser recording to 16 kHz mono WAV, which is what local
 * whisper.cpp accepts, and return it as base64.
 */
export async function toWav16kBase64(blob: Blob): Promise<string> {
  const arrayBuffer = await blob.arrayBuffer();
  const context = new AudioContext({ sampleRate: 16_000 });
  try {
    const audio = await context.decodeAudioData(arrayBuffer.slice(0));
    const samples = mixToMono(audio);
    const wav = encodeWav(samples, audio.sampleRate);
    return bytesToBase64(new Uint8Array(wav));
  } finally {
    void context.close();
  }
}

function mixToMono(audio: AudioBuffer): Float32Array {
  const channels = audio.numberOfChannels;
  if (channels === 1) return audio.getChannelData(0).slice(0);
  const mixed = new Float32Array(audio.length);
  for (let channel = 0; channel < channels; channel += 1) {
    const data = audio.getChannelData(channel);
    for (let index = 0; index < mixed.length; index += 1) {
      mixed[index] += data[index]! / channels;
    }
  }
  return mixed;
}

/** Minimal 44-byte-header PCM16 WAV encoder. */
export function encodeWav(samples: Float32Array, sampleRate: number): ArrayBuffer {
  const bytesPerSample = 2;
  const buffer = new ArrayBuffer(44 + samples.length * bytesPerSample);
  const view = new DataView(buffer);
  writeAscii(view, 0, 'RIFF');
  view.setUint32(4, 36 + samples.length * bytesPerSample, true);
  writeAscii(view, 8, 'WAVE');
  writeAscii(view, 12, 'fmt ');
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * bytesPerSample, true);
  view.setUint16(32, bytesPerSample, true);
  view.setUint16(34, 16, true);
  writeAscii(view, 36, 'data');
  view.setUint32(40, samples.length * bytesPerSample, true);
  let offset = 44;
  for (const sample of samples) {
    const clamped = Math.max(-1, Math.min(1, sample));
    view.setInt16(offset, clamped < 0 ? clamped * 0x8000 : clamped * 0x7fff, true);
    offset += 2;
  }
  return buffer;
}

function writeAscii(view: DataView, offset: number, text: string) {
  for (let index = 0; index < text.length; index += 1) {
    view.setUint8(offset + index, text.charCodeAt(index));
  }
}

export function bytesToBase64(bytes: Uint8Array): string {
  let binary = '';
  const chunk = 0x8000;
  for (let index = 0; index < bytes.length; index += chunk) {
    binary += String.fromCharCode(...bytes.subarray(index, index + chunk));
  }
  return btoa(binary);
}

/** Microphone inputs, with the OS default first. */
export async function listMicrophones(): Promise<MediaDeviceInfo[]> {
  if (!navigator.mediaDevices?.enumerateDevices) return [];
  const devices = await navigator.mediaDevices.enumerateDevices();
  return devices.filter((device) => device.kind === 'audioinput');
}

function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.min(max, Math.max(min, value));
}
