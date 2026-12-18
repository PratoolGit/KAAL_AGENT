import { createVoiceActivityDetector, type VoiceActivityOptions } from "./vad.js";
import type { AudioDeviceInfo, VoiceDeviceList } from "./types.js";

export interface MicrophoneMonitorOptions extends VoiceActivityOptions {
  deviceId?: string;
  fftSize?: number;
  onSpeechStart?(): void;
  onSpeechEnd?(): void;
  onError?(message: string): void;
}

export interface MicrophoneMonitor {
  start(): Promise<boolean>;
  stop(): void;
  readonly running: boolean;
}

export interface MicrophoneMonitorDeps {
  getUserMedia?(constraints: MediaStreamConstraints): Promise<MediaStream>;
  createAudioContext?(): AudioContext;
  requestFrame?(callback: FrameRequestCallback): number;
  cancelFrame?(handle: number): void;
}

export interface MediaDeviceLike {
  deviceId: string;
  kind: string;
  label: string;
}

export interface MediaDevicesLike {
  enumerateDevices(): Promise<MediaDeviceLike[]>;
}

export interface MicrophoneAccessLike {
  getUserMedia(constraints: MediaStreamConstraints): Promise<MediaStream>;
}

export interface AudioDeviceSelection {
  microphone: boolean;
  speaker: boolean;
}

function defaultGetUserMedia(): ((constraints: MediaStreamConstraints) => Promise<MediaStream>) | undefined {
  if (typeof navigator === "undefined") return undefined;
  const media = navigator.mediaDevices;
  if (!media || typeof media.getUserMedia !== "function") return undefined;
  return (constraints) => media.getUserMedia(constraints);
}

function defaultAudioContextFactory(): (() => AudioContext) | undefined {
  if (typeof window === "undefined") return undefined;
  const scoped = window as unknown as { AudioContext?: typeof AudioContext; webkitAudioContext?: typeof AudioContext };
  const Constructor = scoped.AudioContext ?? scoped.webkitAudioContext;
  return Constructor ? () => new Constructor() : undefined;
}

/**
 * Streams microphone amplitude through the VAD so live talk can detect speech
 * while KAAL is speaking. Best-effort barge-in: it relies on browser echo
 * cancellation and is only started after an explicit user opt-in.
 */
export function createMicrophoneMonitor(
  options: MicrophoneMonitorOptions = {},
  deps: MicrophoneMonitorDeps = {}
): MicrophoneMonitor {
  const detector = createVoiceActivityDetector(options);
  const getUserMedia = deps.getUserMedia ?? defaultGetUserMedia();
  const createAudioContext = deps.createAudioContext ?? defaultAudioContextFactory();
  const requestFrame = deps.requestFrame ?? ((callback: FrameRequestCallback) =>
    setTimeout(() => callback(Date.now()), 16) as unknown as number);
  const cancelFrame = deps.cancelFrame ?? ((handle: number) => clearTimeout(handle));

  let stream: MediaStream | null = null;
  let context: AudioContext | null = null;
  let frame: number | null = null;
  let running = false;

  const teardown = () => {
    if (frame !== null) {
      cancelFrame(frame);
      frame = null;
    }
    stream?.getTracks().forEach((track) => track.stop());
    stream = null;
    void context?.close().catch(() => undefined);
    context = null;
    detector.reset();
    running = false;
  };

  return {
    get running() {
      return running;
    },
    async start(): Promise<boolean> {
      if (running) return true;
      if (!getUserMedia || !createAudioContext) {
        options.onError?.("Microphone monitoring is not available in this environment.");
        return false;
      }
      try {
        stream = await getUserMedia({
          audio: {
            ...(options.deviceId ? { deviceId: { exact: options.deviceId } } : {}),
            echoCancellation: true,
            noiseSuppression: true,
            autoGainControl: true
          },
          video: false
        });
        context = createAudioContext();
        const analyser = context.createAnalyser();
        analyser.fftSize = options.fftSize ?? 1024;
        analyser.smoothingTimeConstant = 0.2;
        context.createMediaStreamSource(stream).connect(analyser);
        const buffer = new Float32Array(analyser.fftSize);
        running = true;

        const loop = () => {
          if (!running) return;
          analyser.getFloatTimeDomainData(buffer);
          const event = detector.processFrame(buffer);
          if (event === "speech-start") options.onSpeechStart?.();
          else if (event === "speech-end") options.onSpeechEnd?.();
          frame = requestFrame(loop);
        };
        loop();
        return true;
      } catch (error) {
        teardown();
        options.onError?.(error instanceof Error ? error.message : "Microphone monitoring failed to start.");
        return false;
      }
    },
    stop() {
      teardown();
    }
  };
}

export function defaultMediaDevices(): MediaDevicesLike | undefined {
  if (typeof navigator === "undefined") return undefined;
  const media = navigator.mediaDevices;
  return media && typeof media.enumerateDevices === "function" ? media : undefined;
}

function toDevice(device: MediaDeviceLike): AudioDeviceInfo | null {
  if (device.kind !== "audioinput" && device.kind !== "audiooutput") return null;
  if (!device.deviceId) return null;
  return {
    deviceId: device.deviceId,
    label: device.label.trim() || (device.kind === "audioinput" ? "Microphone" : "Speaker"),
    kind: device.kind
  };
}

/**
 * Lists audio devices without prompting. Labels stay blank until the user grants
 * microphone permission, so callers should offer an explicit permission action.
 */
export async function listAudioDevices(mediaDevices: MediaDevicesLike | undefined = defaultMediaDevices()): Promise<VoiceDeviceList> {
  if (!mediaDevices) return { inputs: [], outputs: [], labelsAvailable: false };
  try {
    const devices = await mediaDevices.enumerateDevices();
    const inputs: AudioDeviceInfo[] = [];
    const outputs: AudioDeviceInfo[] = [];
    const seen = new Set<string>();
    let labelled = 0;
    for (const device of devices) {
      const mapped = toDevice(device);
      if (!mapped) continue;
      const key = `${mapped.kind}:${mapped.deviceId}`;
      if (seen.has(key)) continue;
      seen.add(key);
      if (device.label.trim()) labelled += 1;
      (mapped.kind === "audioinput" ? inputs : outputs).push(mapped);
    }
    const total = inputs.length + outputs.length;
    return { inputs, outputs, labelsAvailable: total > 0 && labelled === total };
  } catch {
    return { inputs: [], outputs: [], labelsAvailable: false };
  }
}

/** Requests microphone access and releases it immediately, revealing device labels. */
export async function requestMicrophoneAccess(
  mediaDevices: MicrophoneAccessLike | undefined,
  deviceId?: string
): Promise<boolean> {
  if (!mediaDevices) return false;
  try {
    const stream = await mediaDevices.getUserMedia({
      audio: {
        ...(deviceId ? { deviceId: { exact: deviceId } } : {}),
        echoCancellation: true,
        noiseSuppression: true,
        autoGainControl: true
      },
      video: false
    });
    stream.getTracks().forEach((track) => track.stop());
    return true;
  } catch {
    return false;
  }
}
