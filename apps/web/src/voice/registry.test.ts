import { describe, expect, it } from "vitest";
import { VoiceProviderRegistry } from "./registry.js";
import type { SpeechToTextProvider, TextToSpeechProvider, VoiceProvider } from "./types.js";

function stt(available: boolean): SpeechToTextProvider {
  return {
    id: "stt",
    label: "stt",
    isSupported: () => available,
    start: () => ({ stop: () => undefined, abort: () => undefined })
  };
}

function tts(available: boolean): TextToSpeechProvider {
  return {
    id: "tts",
    label: "tts",
    isSupported: () => available,
    getVoices: () => [],
    subscribeVoices: () => () => undefined,
    speak: () => null,
    cancel: () => undefined
  };
}

function provider(id: string, sttAvailable: boolean, ttsAvailable: boolean): VoiceProvider {
  return { id, label: id, stt: stt(sttAvailable), tts: tts(ttsAvailable) };
}

describe("voice provider registry", () => {
  it("rejects empty and duplicate provider IDs", () => {
    const registry = new VoiceProviderRegistry();
    registry.register(provider("browser", true, true));
    expect(() => registry.register(provider("  ", true, true))).toThrow(/cannot be empty/i);
    expect(() => registry.register(provider("browser", true, true))).toThrow(/already registered/i);
  });

  it("reports capabilities and streaming support per provider", () => {
    const registry = new VoiceProviderRegistry();
    registry.register(provider("browser", true, false));
    expect(registry.list()).toEqual([
      { id: "browser", label: "browser", sttAvailable: true, ttsAvailable: false, streamingStt: false, streamingTts: false }
    ]);
  });

  it("returns the preferred provider when it serves the capability", () => {
    const registry = new VoiceProviderRegistry();
    registry.register(provider("a", true, true));
    registry.register(provider("b", true, true));
    expect(registry.resolve("b", "stt")?.id).toBe("b");
    expect(registry.resolve("a", "tts")?.id).toBe("a");
  });

  it("falls back to the first provider that serves a missing capability", () => {
    const registry = new VoiceProviderRegistry();
    registry.register(provider("tts-only", false, true));
    registry.register(provider("full", true, true));
    expect(registry.resolve("tts-only", "stt")?.id).toBe("full");
    expect(registry.resolve("tts-only", "tts")?.id).toBe("tts-only");
    expect(registry.resolve("tts-only", "any")?.id).toBe("tts-only");
  });

  it("prefers a provider that can serve any capability over an unusable one", () => {
    const registry = new VoiceProviderRegistry();
    registry.register(provider("dead", false, false));
    registry.register(provider("tts-only", false, true));
    expect(registry.resolve("dead", "any")?.id).toBe("tts-only");
  });

  it("returns the preferred provider when nothing can serve the capability", () => {
    const registry = new VoiceProviderRegistry();
    registry.register(provider("dead", false, false));
    expect(registry.resolve("dead", "stt")?.id).toBe("dead");
    expect(registry.resolve("missing", "stt")?.id).toBe("dead");
  });

  it("returns undefined for an empty registry", () => {
    expect(new VoiceProviderRegistry().resolve("browser", "stt")).toBeUndefined();
  });
});
