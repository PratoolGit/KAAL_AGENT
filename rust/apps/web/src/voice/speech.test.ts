import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  SystemSpeaker,
  bytesToBase64,
  detectCapabilities,
  encodeWav,
  hasRecognition,
  hasSynthesis,
  splitIntoSpeechChunks,
  stripMarkdownForSpeech,
} from './speech';

const originalSynthesis = Object.getOwnPropertyDescriptor(window, 'speechSynthesis');

afterEach(() => {
  if (originalSynthesis) {
    Object.defineProperty(window, 'speechSynthesis', originalSynthesis);
  } else {
    delete (window as unknown as Record<string, unknown>).speechSynthesis;
  }
});

function installSynthesis(voices: Partial<SpeechSynthesisVoice>[]) {
  const spoken: string[] = [];
  const fake = {
    getVoices: () => voices as SpeechSynthesisVoice[],
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
    speak: (utterance: { text: string; onend?: () => void }) => {
      spoken.push(utterance.text);
      utterance.onend?.();
    },
    cancel: () => undefined,
    speaking: false,
  };
  Object.defineProperty(window, 'speechSynthesis', { value: fake, configurable: true });
  class FakeUtterance {
    text: string;
    rate = 1;
    volume = 1;
    voice: unknown = null;
    onstart: (() => void) | null = null;
    onend: (() => void) | null = null;
    onerror: (() => void) | null = null;
    constructor(text: string) {
      this.text = text;
    }
    addEventListener() {}
  }
  (window as unknown as Record<string, unknown>).SpeechSynthesisUtterance = FakeUtterance;
  (globalThis as unknown as Record<string, unknown>).SpeechSynthesisUtterance = FakeUtterance;
  return spoken;
}

describe('capability detection', () => {
  it('reports no synthesis when the webview has none', async () => {
    const caps = await detectCapabilities();
    expect(caps.synthesis).toBe(false);
    expect(caps.voices).toEqual([]);
    expect(caps.notes.some((note) => note.includes('speech synthesis'))).toBe(true);
  });

  it('lists installed voices, local ones first', async () => {
    installSynthesis([
      { name: 'Zira Online', voiceURI: 'zira', localService: false, lang: 'en-US' },
      { name: 'David', voiceURI: 'david', localService: true, lang: 'en-GB' },
    ]);
    expect(hasSynthesis()).toBe(true);
    const caps = await detectCapabilities();
    expect(caps.synthesis).toBe(true);
    expect(caps.voices.map((voice) => voice.name)).toEqual(['David', 'Zira Online']);
  });

  it('does not claim a recognizer when the webview lacks one', () => {
    expect(hasRecognition()).toBe(false);
  });
});

describe('system speaker', () => {
  it('resolves without speaking when synthesis is missing', async () => {
    const speaker = new SystemSpeaker();
    await expect(speaker.speak('hello')).resolves.toBeUndefined();
  });

  it('passes the selected voice and text to the webview', async () => {
    const spoken = installSynthesis([{ name: 'David', voiceURI: 'david', localService: true }]);
    const speaker = new SystemSpeaker();
    const onEnd = vi.fn();
    await speaker.speak('KAAL is ready', { voiceURI: 'david', rate: 1.25, onEnd });
    expect(spoken).toEqual(['KAAL is ready']);
    expect(onEnd).toHaveBeenCalled();
  });
});

describe('wav encoding', () => {
  it('writes a valid 16-bit mono RIFF header', () => {
    const samples = new Float32Array([0, 0.5, -0.5, 1]);
    const buffer = encodeWav(samples, 16_000);
    const view = new DataView(buffer);
    const ascii = (offset: number, length: number) =>
      Array.from({ length }, (_, index) => String.fromCharCode(view.getUint8(offset + index))).join(
        '',
      );
    expect(ascii(0, 4)).toBe('RIFF');
    expect(ascii(8, 4)).toBe('WAVE');
    expect(ascii(12, 4)).toBe('fmt ');
    expect(view.getUint16(20, true)).toBe(1); // PCM
    expect(view.getUint16(22, true)).toBe(1); // mono
    expect(view.getUint32(24, true)).toBe(16_000);
    expect(view.getUint16(34, true)).toBe(16); // bits per sample
    expect(view.getUint32(40, true)).toBe(samples.length * 2);
    expect(buffer.byteLength).toBe(44 + samples.length * 2);
    expect(view.getInt16(44, true)).toBe(0);
    expect(view.getInt16(46, true)).toBeGreaterThan(16_000);
    expect(view.getInt16(48, true)).toBeLessThan(0);
    expect(view.getInt16(50, true)).toBe(32_767);
  });

  it('clamps samples outside the PCM range', () => {
    const buffer = encodeWav(new Float32Array([4, -4]), 8_000);
    const view = new DataView(buffer);
    expect(view.getInt16(44, true)).toBe(32_767);
    expect(view.getInt16(46, true)).toBe(-32_768);
  });

  it('base64-encodes bytes without padding errors', () => {
    expect(bytesToBase64(new Uint8Array([0x52, 0x49, 0x46, 0x46]))).toBe('UklGRg==');
    expect(bytesToBase64(new Uint8Array([]))).toBe('');
  });
});

describe('speech text normalization', () => {
  it('strips markdown formatting and omits fenced code blocks', () => {
    const clean = stripMarkdownForSpeech(
      '## Result\nUse **SQLite** with `WAL` mode.\n```rust\nfn main() {}\n```\nSee [docs](https://example.com).',
    );
    expect(clean).not.toContain('**');
    expect(clean).not.toContain('##');
    expect(clean).not.toContain('fn main');
    expect(clean).toContain('SQLite');
    expect(clean).toContain('Code block omitted.');
    expect(clean).toContain('docs');
  });

  it('splits long text into chunks within the safe length limit', () => {
    const text = Array.from({ length: 10 }, (_, i) => `Sentence number ${i + 1} is spoken clearly.`).join(' ');
    const chunks = splitIntoSpeechChunks(text, 100);
    expect(chunks.length).toBeGreaterThan(2);
    expect(chunks.every((chunk) => chunk.length <= 100)).toBe(true);
  });
});

