import { describe, expect, it } from "vitest";
import { canReplayStep } from "./engine.js";

describe("durable task recovery", () => {
  it("replays an interrupted read-only idempotent tool within its attempt budget", () => {
    expect(canReplayStep("memory.search", 1, 3)).toBe(true);
    expect(canReplayStep("task.list", 2, 3)).toBe(true);
  });
  it("never replays a non-idempotent memory write", () => {
    expect(canReplayStep("memory.save", 0, 1)).toBe(false);
  });
  it("does not replay unknown tools or exhausted attempts", () => {
    expect(canReplayStep("unknown.tool", 0, 2)).toBe(false);
    expect(canReplayStep("memory.search", 3, 3)).toBe(false);
  });
});
