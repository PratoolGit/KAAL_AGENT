import { describe, expect, it } from "vitest";
import { createVoiceActivityDetector, frameLevel } from "./vad.js";

function frame(level: number, length = 32): Float32Array {
  return new Float32Array(length).fill(level);
}

describe("voice activity detection", () => {
  it("measures root-mean-square amplitude", () => {
    expect(frameLevel(frame(0))).toBe(0);
    expect(frameLevel(frame(0.5))).toBeCloseTo(0.5);
    expect(frameLevel(new Float32Array(0))).toBe(0);
  });

  it("requires consecutive loud frames before reporting speech", () => {
    const detector = createVoiceActivityDetector({ threshold: 0.02, minSpeechFrames: 3 });
    expect(detector.processFrame(frame(0.1))).toBe("silence");
    expect(detector.processFrame(frame(0.1))).toBe("silence");
    expect(detector.processFrame(frame(0.1))).toBe("speech-start");
    expect(detector.speaking).toBe(true);
    expect(detector.level).toBeCloseTo(0.1);
  });

  it("holds speech open during the hangover window", () => {
    const detector = createVoiceActivityDetector({ threshold: 0.02, minSpeechFrames: 1, hangoverFrames: 3 });
    expect(detector.processFrame(frame(0.2))).toBe("speech-start");
    expect(detector.processFrame(frame(0))).toBe("speech");
    expect(detector.processFrame(frame(0))).toBe("speech");
    expect(detector.processFrame(frame(0))).toBe("speech-end");
    expect(detector.speaking).toBe(false);
  });

  it("reports a new start after a finished segment", () => {
    const detector = createVoiceActivityDetector({ threshold: 0.02, minSpeechFrames: 1, hangoverFrames: 1 });
    expect(detector.processFrame(frame(0.3))).toBe("speech-start");
    expect(detector.processFrame(frame(0))).toBe("speech-end");
    expect(detector.processFrame(frame(0.3))).toBe("speech-start");
  });

  it("resets accumulated state", () => {
    const detector = createVoiceActivityDetector({ threshold: 0.02, minSpeechFrames: 2 });
    detector.processFrame(frame(0.4));
    detector.reset();
    expect(detector.speaking).toBe(false);
    expect(detector.level).toBe(0);
    expect(detector.processFrame(frame(0.4))).toBe("silence");
  });

  it("clamps invalid thresholds to a usable range", () => {
    const detector = createVoiceActivityDetector({ threshold: -5, minSpeechFrames: 1 });
    expect(detector.processFrame(frame(0.01))).toBe("speech-start");
  });
});
