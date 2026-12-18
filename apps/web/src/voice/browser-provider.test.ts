import { afterEach, describe, expect, it, vi } from "vitest";
import { createBrowserVoiceProvider } from "./browser-provider.js";

type FakeRecognition = {
  lang: string;
  continuous: boolean;
  interimResults: boolean;
  onresult: ((event: { resultIndex: number; results: ArrayLike<{ isFinal: boolean; 0?: { transcript?: string } }> }) => void) | null;
  onerror: ((event: { error: string }) => void) | null;
  onend: (() => void) | null;
  start: ReturnType<typeof vi.fn>;
  stop: ReturnType<typeof vi.fn>;
  abort: ReturnType<typeof vi.fn>;
};

const originalWindow = Object.getOwnPropertyDescriptor(globalThis, "window");
const originalUtterance = Object.getOwnPropertyDescriptor(globalThis, "SpeechSynthesisUtterance");

function restoreGlobals() {
  if (originalWindow) Object.defineProperty(globalThis, "window", originalWindow);
  else Reflect.deleteProperty(globalThis, "window");
  if (originalUtterance) Object.defineProperty(globalThis, "SpeechSynthesisUtterance", originalUtterance);
  else Reflect.deleteProperty(globalThis, "SpeechSynthesisUtterance");
}

afterEach(() => {
  restoreGlobals();
  vi.restoreAllMocks();
});

describe("browser voice provider", () => {
  it("detects speech recognition and synthesis independently", () => {
    Object.defineProperty(globalThis, "window", {
      configurable: true,
      value: { speechSynthesis: { getVoices: () => [] } }
    });
    Object.defineProperty(globalThis, "SpeechSynthesisUtterance", {
      configurable: true,
      value: class FakeUtterance {}
    });

    const provider = createBrowserVoiceProvider();
    expect(provider.stt.isSupported()).toBe(false);
    expect(provider.tts.isSupported()).toBe(true);
  });

  it("forwards recognition options and separates final and interim transcripts", () => {
    let recognition: FakeRecognition | undefined;
    class FakeRecognitionConstructor {
      lang = "";
      continuous = false;
      interimResults = false;
      onresult: FakeRecognition["onresult"] = null;
      onerror: FakeRecognition["onerror"] = null;
      onend: FakeRecognition["onend"] = null;
      start = vi.fn();
      stop = vi.fn();
      abort = vi.fn();
      constructor() {
        recognition = this as unknown as FakeRecognition;
      }
    }

    Object.defineProperty(globalThis, "window", {
      configurable: true,
      value: { SpeechRecognition: FakeRecognitionConstructor }
    });

    const provider = createBrowserVoiceProvider();
    const onResult = vi.fn();
    const onError = vi.fn();
    const onEnd = vi.fn();
    const session = provider.stt.start(
      { language: "hi-IN", continuous: true, interimResults: true },
      { onResult, onError, onEnd }
    );

    expect(recognition?.lang).toBe("hi-IN");
    expect(recognition?.continuous).toBe(true);
    expect(recognition?.interimResults).toBe(true);
    expect(recognition?.start).toHaveBeenCalledOnce();

    recognition?.onresult?.({
      resultIndex: 0,
      results: [
        { isFinal: true, 0: { transcript: "  Hello " } },
        { isFinal: false, 0: { transcript: " KAAL " } }
      ]
    });
    expect(onResult).toHaveBeenCalledWith({ finalText: "Hello", interimText: "KAAL" });

    session.stop();
    session.abort();
    expect(recognition?.stop).toHaveBeenCalledOnce();
    expect(recognition?.abort).toHaveBeenCalledOnce();
  });

  it("uses the selected installed voice and applies language and speaking rate", () => {
    const selectedVoice = { name: "Hindi Voice", lang: "hi-IN" } as SpeechSynthesisVoice;
    const synthesis = {
      getVoices: () => [selectedVoice],
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      cancel: vi.fn(),
      speak: vi.fn()
    };
    class FakeUtterance {
      voice?: SpeechSynthesisVoice;
      lang = "";
      rate = 1;
      onstart: (() => void) | null = null;
      onend: (() => void) | null = null;
      onerror: ((event: { error: string }) => void) | null = null;
      constructor(public text: string) {}
    }

    Object.defineProperty(globalThis, "window", {
      configurable: true,
      value: { speechSynthesis: synthesis }
    });
    Object.defineProperty(globalThis, "SpeechSynthesisUtterance", {
      configurable: true,
      value: FakeUtterance
    });

    const provider = createBrowserVoiceProvider();
    const onStart = vi.fn();
    const onEnd = vi.fn();
    const onError = vi.fn();
    const playback = provider.tts.speak(
      " नमस्ते ",
      { language: "hi-IN", voiceName: "Hindi Voice", rate: 1.2 },
      { onStart, onEnd, onError }
    );

    expect(synthesis.cancel).toHaveBeenCalledOnce();
    expect(synthesis.speak).toHaveBeenCalledOnce();
    const utterance = synthesis.speak.mock.calls[0]?.[0] as FakeUtterance;
    expect(utterance.text).toBe("नमस्ते");
    expect(utterance.voice).toBe(selectedVoice);
    expect(utterance.lang).toBe("hi-IN");
    expect(utterance.rate).toBe(1.2);

    playback?.cancel();
    expect(synthesis.cancel).toHaveBeenCalledTimes(2);
  });
});
