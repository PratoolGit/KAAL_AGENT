import { describe, expect, it, vi } from "vitest";
import {
  detectTauriRuntime,
  listNativeAudioDevices,
  normalizeNativeDevices,
  type NativeAudioDeviceList
} from "./desktop-devices.js";

const payload: NativeAudioDeviceList = {
  host: "Wasapi",
  native: true,
  inputs: [
    { deviceId: "wasapi:in-1", label: " Headset Microphone ", kind: "audioinput", isDefault: true },
    { deviceId: "wasapi:in-2", label: "Webcam Mic", kind: "audioinput", isDefault: false },
    { deviceId: "wasapi:in-1", label: "Duplicate", kind: "audioinput" }
  ],
  outputs: [
    { deviceId: "wasapi:out-1", label: "Speakers", kind: "audiooutput", isDefault: true },
    { deviceId: "", label: "Ghost", kind: "audiooutput" }
  ]
};

describe("tauri runtime detection", () => {
  it("recognises both Tauri globals", () => {
    expect(detectTauriRuntime({ __TAURI_INTERNALS__: {} })).toBe(true);
    expect(detectTauriRuntime({ __TAURI__: {} })).toBe(true);
  });

  it("rejects non-Tauri scopes", () => {
    expect(detectTauriRuntime({})).toBe(false);
    expect(detectTauriRuntime(null)).toBe(false);
    expect(detectTauriRuntime(undefined)).toBe(false);
    expect(detectTauriRuntime("window")).toBe(false);
  });
});

describe("native device normalization", () => {
  it("maps inputs and outputs, trims labels, and drops duplicates and empty ids", () => {
    const inventory = normalizeNativeDevices(payload);
    expect(inventory.host).toBe("Wasapi");
    expect(inventory.devices.inputs).toEqual([
      { deviceId: "wasapi:in-1", label: "Headset Microphone", kind: "audioinput" },
      { deviceId: "wasapi:in-2", label: "Webcam Mic", kind: "audioinput" }
    ]);
    expect(inventory.devices.outputs).toEqual([
      { deviceId: "wasapi:out-1", label: "Speakers", kind: "audiooutput" }
    ]);
    expect(inventory.devices.labelsAvailable).toBe(true);
  });

  it("reports default devices from the native flags", () => {
    const inventory = normalizeNativeDevices(payload);
    expect(inventory.defaultInputId).toBe("wasapi:in-1");
    expect(inventory.defaultOutputId).toBe("wasapi:out-1");
  });

  it("substitutes generic labels and falls back for a missing host", () => {
    const inventory = normalizeNativeDevices({
      host: "  ",
      native: true,
      inputs: [{ deviceId: "in", label: "", kind: "audioinput" }],
      outputs: []
    });
    expect(inventory.host).toBe("System");
    expect(inventory.devices.inputs[0]?.label).toBe("Microphone");
    expect(inventory.devices.labelsAvailable).toBe(true);
  });

  it("handles an empty inventory", () => {
    const inventory = normalizeNativeDevices({ host: "Wasapi", native: true, inputs: [], outputs: [] });
    expect(inventory.devices).toEqual({ inputs: [], outputs: [], labelsAvailable: false });
    expect(inventory.defaultInputId).toBeNull();
  });
});

describe("native device request", () => {
  it("does not invoke outside the desktop runtime", async () => {
    const invokeCommand = vi.fn(async (_command: string) => payload);
    await expect(listNativeAudioDevices(invokeCommand, false)).resolves.toBeNull();
    expect(invokeCommand).not.toHaveBeenCalled();
  });

  it("requests the desktop command and normalizes the response", async () => {
    const invokeCommand = vi.fn(async (_command: string) => payload);
    const inventory = await listNativeAudioDevices(invokeCommand, true);
    expect(invokeCommand).toHaveBeenCalledWith("list_audio_devices");
    expect(inventory?.devices.inputs).toHaveLength(2);
    expect(inventory?.host).toBe("Wasapi");
  });

  it("returns null on command failure or malformed payloads", async () => {
    const failing = vi.fn(async () => { throw new Error("command missing"); });
    await expect(listNativeAudioDevices(failing, true)).resolves.toBeNull();

    const malformed = vi.fn(async () => ({ host: "Wasapi" }) as unknown as NativeAudioDeviceList);
    await expect(listNativeAudioDevices(malformed, true)).resolves.toBeNull();

    const empty = vi.fn(async () => null as unknown as NativeAudioDeviceList);
    await expect(listNativeAudioDevices(empty, true)).resolves.toBeNull();
  });
});
