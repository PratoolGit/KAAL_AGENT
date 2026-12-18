import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createVoiceTurnController, type VoiceTurnPhase } from "./conversation.js";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("voice turn controller", () => {
  it("sends, speaks, and returns to idle", async () => {
    const phases: VoiceTurnPhase[] = [];
    const speak = vi.fn(async () => undefined);
    const controller = createVoiceTurnController({
      send: async () => "Hello from KAAL",
      speak,
      onPhase: (phase) => phases.push(phase)
    });

    await expect(controller.submit("  hi  ")).resolves.toBe(true);
    expect(speak).toHaveBeenCalledWith("Hello from KAAL");
    expect(phases).toEqual(["sending", "speaking", "idle"]);
    expect(controller.phase).toBe("idle");
    expect(controller.busy).toBe(false);
  });

  it("ignores empty transcripts and overlapping submissions", async () => {
    const send = vi.fn(async () => "ok");
    const controller = createVoiceTurnController({ send, speak: async () => undefined });
    await expect(controller.submit("   ")).resolves.toBe(false);
    expect(send).not.toHaveBeenCalled();

    const gate = deferred<string>();
    const slow = createVoiceTurnController({ send: () => gate.promise, speak: async () => undefined });
    const first = slow.submit("first");
    await expect(slow.submit("second")).resolves.toBe(false);
    gate.resolve("done");
    await expect(first).resolves.toBe(true);
  });

  it("aborts a request that exceeds the timeout and reports it", async () => {
    const onError = vi.fn();
    let seenSignal: AbortSignal | undefined;
    const controller = createVoiceTurnController({
      send: (_text, signal) => {
        seenSignal = signal;
        return new Promise<string>(() => undefined);
      },
      speak: async () => undefined,
      onError,
      timeoutMs: 1_000,
      maxAttempts: 1
    });

    const turn = controller.submit("are you there");
    await vi.advanceTimersByTimeAsync(1_000);
    await expect(turn).resolves.toBe(false);
    expect(seenSignal?.aborted).toBe(true);
    expect(onError).toHaveBeenCalledWith(expect.objectContaining({ code: "timeout" }));
    expect(controller.phase).toBe("error");
  });

  it("retries transient failures with backoff before speaking", async () => {
    const send = vi.fn()
      .mockRejectedValueOnce(new Error("socket closed"))
      .mockResolvedValueOnce("recovered");
    const speak = vi.fn(async () => undefined);
    const controller = createVoiceTurnController({
      send,
      speak,
      retryDelayMs: 100,
      maxAttempts: 2
    });

    const turn = controller.submit("hello");
    await vi.advanceTimersByTimeAsync(100);
    await expect(turn).resolves.toBe(true);
    expect(send).toHaveBeenCalledTimes(2);
    expect(speak).toHaveBeenCalledWith("recovered");
  });

  it("stops after the final attempt and surfaces the last error", async () => {
    const onError = vi.fn();
    const send = vi.fn(async () => { throw new Error("offline"); });
    const controller = createVoiceTurnController({ send, speak: async () => undefined, onError, retryDelayMs: 10, maxAttempts: 2 });

    const turn = controller.submit("hello");
    await vi.advanceTimersByTimeAsync(20);
    await expect(turn).resolves.toBe(false);
    expect(send).toHaveBeenCalledTimes(2);
    expect(onError).toHaveBeenCalledWith(expect.objectContaining({ code: "network", message: "offline" }));
  });

  it("cancels an in-flight request without reporting an error", async () => {
    const onError = vi.fn();
    let seenSignal: AbortSignal | undefined;
    const controller = createVoiceTurnController({
      send: (_text, signal) => {
        seenSignal = signal;
        return new Promise<string>(() => undefined);
      },
      speak: async () => undefined,
      onError
    });

    const turn = controller.submit("long request");
    await vi.advanceTimersByTimeAsync(0);
    controller.cancel();
    await expect(turn).resolves.toBe(false);
    expect(seenSignal?.aborted).toBe(true);
    expect(onError).not.toHaveBeenCalled();
    expect(controller.phase).toBe("idle");
  });

  it("stops playback when cancelled while speaking", async () => {
    const playback = deferred<void>();
    const stopSpeaking = vi.fn();
    const controller = createVoiceTurnController({
      send: async () => "a long spoken reply",
      speak: () => playback.promise,
      stopSpeaking
    });

    const turn = controller.submit("tell me a story");
    await vi.advanceTimersByTimeAsync(0);
    expect(controller.phase).toBe("speaking");
    controller.cancel();
    expect(stopSpeaking).toHaveBeenCalledOnce();
    await expect(turn).resolves.toBe(false);
    playback.resolve();
    await vi.advanceTimersByTimeAsync(0);
    expect(controller.phase).toBe("idle");
  });

  it("reports playback failures as provider errors", async () => {
    const onError = vi.fn();
    const controller = createVoiceTurnController({
      send: async () => "reply",
      speak: async () => { throw new Error("no audio device"); },
      onError
    });
    await expect(controller.submit("hello")).resolves.toBe(false);
    expect(onError).toHaveBeenCalledWith(expect.objectContaining({ code: "network", message: "no audio device" }));
    expect(controller.phase).toBe("error");
  });

  it("disposes cleanly and rejects further turns", async () => {
    const stopSpeaking = vi.fn();
    const controller = createVoiceTurnController({
      send: async () => "reply",
      speak: () => new Promise<void>(() => undefined),
      stopSpeaking
    });
    const turn = controller.submit("hello");
    await vi.advanceTimersByTimeAsync(0);
    controller.dispose();
    await expect(turn).resolves.toBe(false);
    expect(stopSpeaking).toHaveBeenCalled();
    await expect(controller.submit("again")).resolves.toBe(false);
  });
});
