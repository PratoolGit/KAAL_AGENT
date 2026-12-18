import type { VoiceError } from "./types.js";

export type VoiceTurnPhase = "idle" | "sending" | "speaking" | "error";

export interface VoiceTurnControllerOptions {
  /** Performs the assistant request. Must reject when the signal aborts. */
  send(text: string, signal: AbortSignal): Promise<string>;
  /** Plays the assistant reply. Resolves when playback finishes or is cancelled. */
  speak(text: string): Promise<void>;
  /** Stops any playback started by speak(). Called on cancel. */
  stopSpeaking?(): void;
  onPhase?(phase: VoiceTurnPhase): void;
  onError?(error: VoiceError): void;
  /** Wall-clock budget for one request attempt. */
  timeoutMs?: number;
  /** Total attempts including the first one. */
  maxAttempts?: number;
  retryDelayMs?: number;
}

export interface VoiceTurnController {
  submit(text: string): Promise<boolean>;
  cancel(): void;
  readonly phase: VoiceTurnPhase;
  readonly busy: boolean;
  dispose(): void;
}

type Timer = ReturnType<typeof setTimeout>;

const DEFAULT_TIMEOUT_MS = 45_000;
const DEFAULT_MAX_ATTEMPTS = 2;
const DEFAULT_RETRY_DELAY_MS = 600;

function isRetryable(error: VoiceError): boolean {
  return error.code === "timeout" || error.code === "network" || error.code === "provider-error";
}

function classify(error: unknown, timedOut: boolean): VoiceError {
  if (timedOut) return { code: "timeout", message: "The assistant did not respond in time." };
  if (error instanceof DOMException && error.name === "AbortError") {
    return { code: "cancelled", message: "The request was cancelled." };
  }
  const message = error instanceof Error ? error.message : "The assistant request failed.";
  return { code: "network", message };
}

/**
 * Drives one voice turn: send the transcript, wait with a hard timeout, retry
 * transient failures with backoff, then speak the reply. Cancelling aborts the
 * in-flight request and playback so a new turn can start immediately.
 */
export function createVoiceTurnController(options: VoiceTurnControllerOptions): VoiceTurnController {
  const timeoutMs = Math.max(1_000, options.timeoutMs ?? DEFAULT_TIMEOUT_MS);
  const maxAttempts = Math.max(1, Math.floor(options.maxAttempts ?? DEFAULT_MAX_ATTEMPTS));
  const retryDelayMs = Math.max(0, options.retryDelayMs ?? DEFAULT_RETRY_DELAY_MS);

  let phase: VoiceTurnPhase = "idle";
  let active = false;
  let cancelled = false;
  let disposed = false;
  let attemptAbort: AbortController | null = null;
  let timer: Timer | null = null;
  let retryTimer: Timer | null = null;
  let settleCancel: (() => void) | null = null;
  let settleSpeak: (() => void) | null = null;

  const setPhase = (next: VoiceTurnPhase) => {
    phase = next;
    options.onPhase?.(next);
  };

  const clearTimers = () => {
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
    if (retryTimer !== null) {
      clearTimeout(retryTimer);
      retryTimer = null;
    }
  };

  const wait = (ms: number) =>
    new Promise<void>((resolve) => {
      retryTimer = setTimeout(() => {
        retryTimer = null;
        resolve();
      }, ms);
    });

  const runAttempt = (text: string): Promise<{ reply: string } | { error: VoiceError }> =>
    new Promise((resolve) => {
      const controller = new AbortController();
      attemptAbort = controller;
      let timedOut = false;
      let settled = false;

      const finish = (result: { reply: string } | { error: VoiceError }) => {
        if (settled) return;
        settled = true;
        clearTimers();
        settleCancel = null;
        attemptAbort = null;
        resolve(result);
      };

      settleCancel = () => {
        controller.abort();
        finish({ error: { code: "cancelled", message: "The request was cancelled." } });
      };

      timer = setTimeout(() => {
        timer = null;
        timedOut = true;
        controller.abort();
        finish({ error: classify(undefined, true) });
      }, timeoutMs);

      options.send(text, controller.signal).then(
        (reply) => finish({ reply }),
        (error: unknown) => finish({ error: classify(error, timedOut) })
      );
    });

  const runTurn = async (text: string): Promise<boolean> => {
    let lastError: VoiceError = { code: "provider-error", message: "The assistant request failed." };
    for (let attempt = 1; attempt <= maxAttempts; attempt += 1) {
      if (cancelled || disposed) return false;
      const result = await runAttempt(text);
      if (cancelled || disposed) return false;
      if ("reply" in result) {
        if (!result.reply.trim()) {
          lastError = { code: "provider-error", message: "The assistant returned an empty reply." };
        } else {
          setPhase("speaking");
          try {
            await Promise.race([
              options.speak(result.reply),
              new Promise<void>((resolve) => {
                settleSpeak = resolve;
              })
            ]);
            settleSpeak = null;
          } catch (error) {
            settleSpeak = null;
            lastError = classify(error, false);
            setPhase("error");
            options.onError?.(lastError);
            return false;
          }
          if (cancelled || disposed) return false;
          setPhase("idle");
          return true;
        }
      } else {
        lastError = result.error;
        if (lastError.code === "cancelled") return false;
      }
      if (attempt < maxAttempts && isRetryable(lastError)) {
        await wait(retryDelayMs * 2 ** (attempt - 1));
      } else {
        break;
      }
    }
    setPhase("error");
    options.onError?.(lastError);
    return false;
  };

  return {
    submit(text: string): Promise<boolean> {
      const clean = text.trim();
      if (!clean || active || disposed) return Promise.resolve(false);
      active = true;
      cancelled = false;
      setPhase("sending");
      return runTurn(clean).finally(() => {
        active = false;
        if (!cancelled && !disposed && phase !== "error" && phase !== "idle") setPhase("idle");
      });
    },
    cancel(): void {
      if (!active) return;
      cancelled = true;
      clearTimers();
      settleCancel?.();
      settleSpeak?.();
      settleSpeak = null;
      try {
        options.stopSpeaking?.();
      } catch {
        // Playback cancellation must not throw into the caller.
      }
      setPhase("idle");
    },
    get phase() {
      return phase;
    },
    get busy() {
      return active;
    },
    dispose(): void {
      disposed = true;
      cancelled = true;
      clearTimers();
      settleCancel?.();
      settleSpeak?.();
      settleSpeak = null;
      try {
        options.stopSpeaking?.();
      } catch {
        // Ignore playback teardown failures during disposal.
      }
      active = false;
      setPhase("idle");
    }
  };
}
