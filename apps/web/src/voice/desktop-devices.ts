import { invoke } from "@tauri-apps/api/core";
import type { AudioDeviceInfo, VoiceDeviceList } from "./types.js";

export interface NativeAudioDevice {
  deviceId: string;
  label: string;
  kind: "audioinput" | "audiooutput";
  isDefault?: boolean;
}

export interface NativeAudioDeviceList {
  inputs: NativeAudioDevice[];
  outputs: NativeAudioDevice[];
  host: string;
  native: boolean;
}

export interface NativeAudioInventory {
  devices: VoiceDeviceList;
  host: string;
  defaultInputId: string | null;
  defaultOutputId: string | null;
}

export type NativeInvoker = (command: string) => Promise<unknown>;

export function detectTauriRuntime(candidate: unknown): boolean {
  if (!candidate || typeof candidate !== "object") return false;
  const scope = candidate as Record<string, unknown>;
  return "__TAURI_INTERNALS__" in scope || "__TAURI__" in scope;
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && detectTauriRuntime(window);
}

function toDevice(device: NativeAudioDevice): AudioDeviceInfo | null {
  if (device.kind !== "audioinput" && device.kind !== "audiooutput") return null;
  const deviceId = device.deviceId.trim();
  if (!deviceId) return null;
  return {
    deviceId,
    label: device.label.trim() || (device.kind === "audioinput" ? "Microphone" : "Speaker"),
    kind: device.kind
  };
}

function collect(
  devices: NativeAudioDevice[],
  kind: "audioinput" | "audiooutput"
): { devices: AudioDeviceInfo[]; defaultId: string | null } {
  const seen = new Set<string>();
  const collected: AudioDeviceInfo[] = [];
  let defaultId: string | null = null;
  for (const device of devices) {
    const mapped = toDevice(device);
    if (!mapped || mapped.kind !== kind) continue;
    const key = `${mapped.kind}:${mapped.deviceId}`;
    if (seen.has(key)) continue;
    seen.add(key);
    if (device.isDefault && defaultId === null) defaultId = mapped.deviceId;
    collected.push(mapped);
  }
  return { devices: collected, defaultId };
}

/** Maps the desktop shell payload onto the browser device shape without inventing defaults. */
export function normalizeNativeDevices(list: NativeAudioDeviceList): NativeAudioInventory {
  const inputs = collect(list.inputs, "audioinput");
  const outputs = collect(list.outputs, "audiooutput");
  const total = inputs.devices.length + outputs.devices.length;
  return {
    devices: { inputs: inputs.devices, outputs: outputs.devices, labelsAvailable: total > 0 },
    host: list.host.trim() || "System",
    defaultInputId: inputs.defaultId,
    defaultOutputId: outputs.defaultId
  };
}

function isNativeDeviceList(value: unknown): value is NativeAudioDeviceList {
  if (!value || typeof value !== "object") return false;
  const candidate = value as { inputs?: unknown; outputs?: unknown; host?: unknown };
  return Array.isArray(candidate.inputs) && Array.isArray(candidate.outputs) && typeof candidate.host === "string";
}

/**
 * Asks the Tauri shell for WASAPI devices. Returns null outside the desktop app,
 * when the command is unavailable, or when the payload is malformed, so callers
 * keep the browser device list instead of failing.
 */
export async function listNativeAudioDevices(
  invokeCommand: NativeInvoker = invoke,
  runtime: boolean = isTauriRuntime()
): Promise<NativeAudioInventory | null> {
  if (!runtime) return null;
  try {
    const payload = await invokeCommand("list_audio_devices");
    if (!isNativeDeviceList(payload)) return null;
    return normalizeNativeDevices(payload);
  } catch {
    return null;
  }
}
