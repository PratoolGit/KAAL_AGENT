import { afterEach, describe, expect, it, vi } from "vitest";
import {
  createMicrophoneMonitor,
  listAudioDevices,
  requestMicrophoneAccess,
  type MediaDevicesLike
} from "./audio.js";

afterEach(() => {
  vi.restoreAllMocks();
});

function devices(list: Array<{ deviceId: string; kind: string; label: string }>): MediaDevicesLike {
  return { enumerateDevices: async () => list };
}

describe("audio device discovery", () => {
  it("separates inputs and outputs and reports label availability", async () => {
    const result = await listAudioDevices(
      devices([
        { deviceId: "mic-1", kind: "audioinput", label: "Headset Mic" },
        { deviceId: "spk-1", kind: "audiooutput", label: "Headphones" },
        { deviceId: "cam-1", kind: "videoinput", label: "Webcam" }
      ])
    );
    expect(result.inputs).toEqual([{ deviceId: "mic-1", label: "Headset Mic", kind: "audioinput" }]);
    expect(result.outputs).toEqual([{ deviceId: "spk-1", label: "Headphones", kind: "audiooutput" }]);
    expect(result.labelsAvailable).toBe(true);
  });

  it("falls back to generic labels and flags missing permission", async () => {
    const result = await listAudioDevices(
      devices([
        { deviceId: "mic-1", kind: "audioinput", label: "" },
        { deviceId: "spk-1", kind: "audiooutput", label: "Speaker" }
      ])
    );
    expect(result.inputs[0]?.label).toBe("Microphone");
    expect(result.labelsAvailable).toBe(false);
  });

  it("ignores duplicates and empty device IDs", async () => {
    const result = await listAudioDevices(
      devices([
        { deviceId: "mic-1", kind: "audioinput", label: "One" },
        { deviceId: "mic-1", kind: "audioinput", label: "One" },
        { deviceId: "", kind: "audioinput", label: "Ghost" }
      ])
    );
    expect(result.inputs).toHaveLength(1);
  });

  it("returns an empty list without a media-device API or on failure", async () => {
    expect(await listAudioDevices(undefined)).toEqual({ inputs: [], outputs: [], labelsAvailable: false });
    const broken: MediaDevicesLike = { enumerateDevices: async () => { throw new Error("blocked"); } };
    expect(await listAudioDevices(broken)).toEqual({ inputs: [], outputs: [], labelsAvailable: false });
  });

  it("requests microphone access and releases the stream", async () => {
    const stop = vi.fn();
    const getUserMedia = vi.fn(async (_constraints: MediaStreamConstraints) => ({ getTracks: () => [{ stop }] }) as unknown as MediaStream);
    await expect(requestMicrophoneAccess({ getUserMedia }, "mic-1")).resolves.toBe(true);
    expect(getUserMedia).toHaveBeenCalledOnce();
    expect(getUserMedia.mock.calls[0]?.[0]).toMatchObject({ audio: { deviceId: { exact: "mic-1" } } });
    expect(stop).toHaveBeenCalledOnce();

    const denied = { getUserMedia: async () => { throw new Error("denied"); } };
    await expect(requestMicrophoneAccess(denied)).resolves.toBe(false);
    await expect(requestMicrophoneAccess(undefined)).resolves.toBe(false);
  });
});

describe("microphone monitor", () => {
  function harness(level: () => number) {
    const frames: FrameRequestCallback[] = [];
    const stopTrack = vi.fn();
    const close = vi.fn(async () => undefined);
    const analyser = {
      fftSize: 0,
      smoothingTimeConstant: 0,
      getFloatTimeDomainData: (buffer: Float32Array) => buffer.fill(level())
    };
    const context = {
      createAnalyser: () => analyser,
      createMediaStreamSource: () => ({ connect: vi.fn() }),
      close
    } as unknown as AudioContext;
    const getUserMedia = vi.fn(async (_constraints: MediaStreamConstraints) => ({ getTracks: () => [{ stop: stopTrack }] }) as unknown as MediaStream);
    return {
      frames,
      stopTrack,
      close,
      getUserMedia,
      deps: {
        getUserMedia,
        createAudioContext: () => context,
        requestFrame: (callback: FrameRequestCallback) => frames.push(callback),
        cancelFrame: vi.fn()
      }
    };
  }

  const tick = (frames: FrameRequestCallback[]) => {
    const next = frames.shift();
    next?.(Date.now());
  };

  it("reports speech start and end from audio frames", async () => {
    let level = 0;
    const harnessed = harness(() => level);
    const onSpeechStart = vi.fn();
    const onSpeechEnd = vi.fn();
    const monitor = createMicrophoneMonitor(
      { threshold: 0.02, minSpeechFrames: 2, hangoverFrames: 2, onSpeechStart, onSpeechEnd },
      harnessed.deps
    );

    await expect(monitor.start()).resolves.toBe(true);
    expect(monitor.running).toBe(true);
    expect(harnessed.getUserMedia.mock.calls[0]?.[0]).toMatchObject({
      audio: { echoCancellation: true, noiseSuppression: true },
      video: false
    });

    tick(harnessed.frames);
    expect(onSpeechStart).not.toHaveBeenCalled();
    level = 0.4;
    tick(harnessed.frames);
    tick(harnessed.frames);
    expect(onSpeechStart).toHaveBeenCalledOnce();

    level = 0;
    tick(harnessed.frames);
    tick(harnessed.frames);
    expect(onSpeechEnd).toHaveBeenCalledOnce();

    monitor.stop();
    expect(monitor.running).toBe(false);
    expect(harnessed.stopTrack).toHaveBeenCalledOnce();
    expect(harnessed.close).toHaveBeenCalledOnce();
  });

  it("fails gracefully without microphone support", async () => {
    const onError = vi.fn();
    const monitor = createMicrophoneMonitor({ onError }, {});
    await expect(monitor.start()).resolves.toBe(false);
    expect(onError).toHaveBeenCalledOnce();
  });

  it("cleans up when the microphone request is denied", async () => {
    const onError = vi.fn();
    const monitor = createMicrophoneMonitor(
      { onError },
      {
        getUserMedia: async () => { throw new Error("NotAllowedError"); },
        createAudioContext: () => ({}) as AudioContext,
        requestFrame: () => 1,
        cancelFrame: vi.fn()
      }
    );
    await expect(monitor.start()).resolves.toBe(false);
    expect(onError).toHaveBeenCalledWith("NotAllowedError");
    expect(monitor.running).toBe(false);
  });
});
