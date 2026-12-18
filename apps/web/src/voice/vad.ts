export interface VoiceActivityOptions {
  /** Root-mean-square amplitude treated as speech, in the 0..1 range. */
  threshold?: number;
  /** Silent frames required before a speech segment is considered finished. */
  hangoverFrames?: number;
  /** Consecutive loud frames required before speech is reported as started. */
  minSpeechFrames?: number;
}

export type VoiceActivityEvent = "speech-start" | "speech" | "speech-end" | "silence";

export interface VoiceActivityDetector {
  readonly speaking: boolean;
  readonly level: number;
  processFrame(samples: Float32Array): VoiceActivityEvent;
  reset(): void;
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

export function frameLevel(samples: Float32Array): number {
  if (samples.length === 0) return 0;
  let sum = 0;
  for (let index = 0; index < samples.length; index += 1) {
    const value = samples[index] ?? 0;
    sum += value * value;
  }
  return Math.sqrt(sum / samples.length);
}

/**
 * Energy-based voice activity detection over successive audio frames.
 * Deterministic and side-effect free so it can run on any audio source.
 */
export function createVoiceActivityDetector(options: VoiceActivityOptions = {}): VoiceActivityDetector {
  const threshold = clamp(options.threshold ?? 0.02, 0.001, 1);
  const hangoverFrames = Math.max(1, Math.floor(options.hangoverFrames ?? 12));
  const minSpeechFrames = Math.max(1, Math.floor(options.minSpeechFrames ?? 2));

  let speechRun = 0;
  let silenceRun = 0;
  let speaking = false;
  let level = 0;

  return {
    get speaking() {
      return speaking;
    },
    get level() {
      return level;
    },
    processFrame(samples: Float32Array): VoiceActivityEvent {
      level = frameLevel(samples);
      if (level >= threshold) {
        silenceRun = 0;
        speechRun += 1;
        if (!speaking && speechRun >= minSpeechFrames) {
          speaking = true;
          return "speech-start";
        }
        return speaking ? "speech" : "silence";
      }
      speechRun = 0;
      if (!speaking) return "silence";
      silenceRun += 1;
      if (silenceRun >= hangoverFrames) {
        speaking = false;
        silenceRun = 0;
        return "speech-end";
      }
      return "speech";
    },
    reset() {
      speechRun = 0;
      silenceRun = 0;
      speaking = false;
      level = 0;
    }
  };
}
