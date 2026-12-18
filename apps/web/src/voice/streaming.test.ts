import { describe, expect, it } from "vitest";
import { createTranscriptAssembler, fullTranscript, normalizeTranscript } from "./streaming.js";

describe("transcript assembler", () => {
  it("replaces partial text and appends finalized text", () => {
    const assembler = createTranscriptAssembler();
    expect(assembler.push({ text: "hello", final: false })).toEqual({ finalText: "", interimText: "hello" });
    expect(assembler.push({ text: "hello there", final: false })).toEqual({ finalText: "", interimText: "hello there" });
    expect(assembler.push({ text: "hello there", final: true })).toEqual({ finalText: "hello there", interimText: "" });
    expect(assembler.push({ text: "general", final: true })).toEqual({ finalText: "hello there general", interimText: "" });
  });

  it("keeps the latest partial alongside earlier finals", () => {
    const assembler = createTranscriptAssembler();
    assembler.push({ text: "one", final: true });
    expect(assembler.push({ text: "two", final: false })).toEqual({ finalText: "one", interimText: "two" });
  });

  it("drops a final that repeats text already recorded", () => {
    const assembler = createTranscriptAssembler();
    assembler.push({ text: "repeat me", final: true });
    expect(assembler.push({ text: "repeat me", final: true })).toEqual({ finalText: "repeat me", interimText: "" });
    expect(assembler.push({ text: "  repeat   me ", final: true }).finalText).toBe("repeat me");
  });

  it("clears a partial that was already finalized", () => {
    const assembler = createTranscriptAssembler();
    assembler.push({ text: "done", final: true });
    expect(assembler.push({ text: "done", final: false })).toEqual({ finalText: "done", interimText: "" });
  });

  it("normalizes whitespace and ignores empty chunks", () => {
    const assembler = createTranscriptAssembler();
    expect(assembler.push({ text: "   ", final: true })).toEqual({ finalText: "", interimText: "" });
    expect(assembler.push({ text: "  spaced\n out  ", final: true }).finalText).toBe("spaced out");
    expect(normalizeTranscript(" a\t b ")).toBe("a b");
  });

  it("resets and reports emptiness", () => {
    const assembler = createTranscriptAssembler();
    assembler.push({ text: "temporary", final: false });
    expect(assembler.empty).toBe(false);
    expect(assembler.reset()).toEqual({ finalText: "", interimText: "" });
    expect(assembler.empty).toBe(true);
  });

  it("joins finals and partials for display", () => {
    expect(fullTranscript({ finalText: "hello", interimText: "world" })).toBe("hello world");
    expect(fullTranscript({ finalText: "hello", interimText: "" })).toBe("hello");
    expect(fullTranscript({ finalText: "", interimText: "" })).toBe("");
  });
});
