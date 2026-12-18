// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_VOICE_PREFERENCES, VOICE_PREFERENCES_KEY } from "./preferences.js";
import { getVoiceProviderRegistry } from "./registry.js";
import { useVoiceControls } from "./useVoiceControls.js";
import type { RecognitionHandlers, SpeechSynthesisHandlers, VoiceProvider } from "./types.js";

type FakeState = {
  recognition: RecognitionHandlers | null;
  synthesis: SpeechSynthesisHandlers | null;
  starts: number;
  cancelled: number;
  spoken: string[];
};

const fake: FakeState = { recognition: null, synthesis: null, starts: 0, cancelled: 0, spoken: [] };

const fakeProvider: VoiceProvider = {
  id: "test-double",
  label: "Test double",
  stt: {
    id: "test-stt",
    label: "Test STT",
    isSupported: () => true,
    start: (_options, handlers) => {
      fake.recognition = handlers;
      fake.starts += 1;
      return { stop: vi.fn(), abort: vi.fn() };
    }
  },
  tts: {
    id: "test-tts",
    label: "Test TTS",
    isSupported: () => true,
    getVoices: () => [],
    subscribeVoices: () => () => undefined,
    speak: (text, _options, handlers) => {
      fake.spoken.push(text);
      fake.synthesis = handlers;
      return { cancel: vi.fn() };
    },
    cancel: () => {
      fake.cancelled += 1;
    }
  }
};

if (!getVoiceProviderRegistry().get("test-double")) getVoiceProviderRegistry().register(fakeProvider);

function Harness({
  request,
  onTranscript
}: {
  request?: (text: string, signal: AbortSignal) => Promise<string>;
  onTranscript?: (text: string, live: boolean) => void;
}) {
  const voice = useVoiceControls(onTranscript ?? (() => undefined), () => undefined, request ? { request } : {});
  return (
    <div>
      <span data-testid="phase">{voice.phase}</span>
      <span data-testid="live">{String(voice.liveTalk)}</span>
      <span data-testid="final">{voice.finalTranscript}</span>
      <span data-testid="interim">{voice.interimTranscript}</span>
      <span data-testid="stt">{String(voice.recognitionSupported)}</span>
      <span data-testid="tts">{String(voice.synthesisSupported)}</span>
      <span data-testid="fallback">{String(voice.providerFallback)}</span>
      <span data-testid="providers">{voice.providers.map((item) => item.id).join(",")}</span>
      <button onClick={voice.startLive}>start</button>
      <button onClick={voice.stopLive}>stop</button>
      <button onClick={voice.cancelTurn}>cancel</button>
      <button onClick={voice.startPushToTalk}>ptt</button>
      <button onClick={() => voice.setProviderId("browser")}>browser</button>
      <button onClick={() => voice.setProviderId("test-double")}>double</button>
    </div>
  );
}

function useProvider(id: string) {
  localStorage.setItem(
    VOICE_PREFERENCES_KEY,
    JSON.stringify({ ...DEFAULT_VOICE_PREFERENCES, providerId: id, bargeIn: false })
  );
}

beforeEach(() => {
  fake.recognition = null;
  fake.synthesis = null;
  fake.starts = 0;
  fake.cancelled = 0;
  fake.spoken = [];
  localStorage.clear();
  useProvider("test-double");
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("useVoiceControls live session", () => {
  it("starts a live session with continuous recognition", () => {
    render(<Harness />);
    fireEvent.click(screen.getByText("start"));
    expect(screen.getByTestId("phase").textContent).toBe("listening");
    expect(screen.getByTestId("live").textContent).toBe("true");
    expect(fake.starts).toBe(1);
    expect(fake.recognition).not.toBeNull();
  });

  it("sends a finalized transcript and speaks the reply", async () => {
    const request = vi.fn(async (_text: string, _signal: AbortSignal) => "Hi there");
    render(<Harness request={request} />);
    fireEvent.click(screen.getByText("start"));

    await act(async () => {
      fake.recognition?.onResult({ finalText: "hello world", interimText: "" });
      await Promise.resolve();
    });

    await waitFor(() => expect(request).toHaveBeenCalledTimes(1));
    expect(request.mock.calls[0]?.[0]).toBe("hello world");
    expect(request.mock.calls[0]?.[1]).toBeInstanceOf(AbortSignal);
    expect(screen.getByTestId("final").textContent).toBe("hello world");
    await waitFor(() => expect(fake.spoken).toEqual(["Hi there"]));

    act(() => fake.synthesis?.onStart());
    expect(screen.getByTestId("phase").textContent).toBe("speaking");

    act(() => fake.synthesis?.onEnd());
    expect(screen.getByTestId("phase").textContent).toBe("listening");
  });

  it("keeps partial text separate from the finalized transcript", async () => {
    const request = vi.fn(async (_text: string, _signal: AbortSignal) => "ok");
    render(<Harness request={request} />);
    fireEvent.click(screen.getByText("start"));

    act(() => fake.recognition?.onResult({ finalText: "", interimText: "hello" }));
    expect(screen.getByTestId("interim").textContent).toBe("hello");
    expect(request).not.toHaveBeenCalled();

    await act(async () => {
      fake.recognition?.onResult({ finalText: "hello there", interimText: "" });
      await Promise.resolve();
    });
    await waitFor(() => expect(request).toHaveBeenCalledWith("hello there", expect.any(AbortSignal)));
    expect(screen.getByTestId("interim").textContent).toBe("");
  });

  it("cancels an in-flight live turn and returns to listening", async () => {
    let signal: AbortSignal | undefined;
    const request = vi.fn((_text: string, requestSignal: AbortSignal) => {
      signal = requestSignal;
      return new Promise<string>((_resolve, reject) => {
        requestSignal.addEventListener("abort", () => reject(new DOMException("Aborted", "AbortError")));
      });
    });
    render(<Harness request={request} />);
    fireEvent.click(screen.getByText("start"));

    await act(async () => {
      fake.recognition?.onResult({ finalText: "wait for me", interimText: "" });
      await Promise.resolve();
    });
    await waitFor(() => expect(screen.getByTestId("phase").textContent).toBe("thinking"));

    await act(async () => {
      fireEvent.click(screen.getByText("cancel"));
      await Promise.resolve();
    });

    expect(signal?.aborted).toBe(true);
    expect(screen.getByTestId("phase").textContent).toBe("listening");
    expect(screen.getByTestId("live").textContent).toBe("true");
  });

  it("falls back to a provider that supports speech input", () => {
    useProvider("browser");
    render(<Harness />);
    expect(screen.getByTestId("stt").textContent).toBe("true");
    expect(screen.getByTestId("fallback").textContent).toBe("true");
  });

  it("reports the browser provider as unable to capture in this environment", () => {
    useProvider("test-double");
    render(<Harness />);
    fireEvent.click(screen.getByText("browser"));
    expect(screen.getByTestId("fallback").textContent).toBe("true");
    fireEvent.click(screen.getByText("double"));
    expect(screen.getByTestId("fallback").textContent).toBe("false");
  });
});

describe("useVoiceControls push to talk", () => {
  it("captures one utterance for review without sending it", async () => {
    const onTranscript = vi.fn();
    const request = vi.fn(async (_text: string, _signal: AbortSignal) => "unused");
    render(<Harness request={request} onTranscript={onTranscript} />);
    fireEvent.click(screen.getByText("ptt"));

    await act(async () => {
      fake.recognition?.onResult({ finalText: "draft this", interimText: "" });
      await Promise.resolve();
    });

    expect(screen.getByTestId("phase").textContent).toBe("transcribed");
    expect(screen.getByTestId("final").textContent).toBe("draft this");
    expect(onTranscript).toHaveBeenCalledWith("draft this", false);
    expect(request).not.toHaveBeenCalled();
  });
});
