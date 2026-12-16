import { describe, expect, it } from "vitest";
import { buildTaskCompletionResult, canReplayStep } from "./engine.js";

describe("task completion evidence", () => {
  it("records successful tool responses without claiming external verification", () => {
    const result = buildTaskCompletionResult([
      { step_order: 1, title: "Search memory", tool_id: "memory.search", output: { count: 2 } },
      { step_order: 0, title: "List tasks", tool_id: "task.list", output: [] }
    ], "2026-12-16T10:00:00.000Z");

    expect(result.summary).toBe("All 2 authorized tool steps returned successfully.");
    expect(result.completedAt).toBe("2026-12-16T10:00:00.000Z");
    expect(result.completedSteps.map(step => step.stepOrder)).toEqual([0, 1]);
    expect(result.verification.status).toBe("not_independently_verified");
    expect(result.verification.message).toContain("has not independently verified");
  });

  it("refuses to create a completion report without successful tool evidence", () => {
    expect(() => buildTaskCompletionResult([])).toThrow(/without successful tool execution evidence/);
  });

  it("records whether each successful tool returned an output value", () => {
    const result = buildTaskCompletionResult([
      { step_order: 0, title: "Empty result", tool_id: "task.list", output: null }
    ]);
    expect(result.completedSteps[0]?.outputRecorded).toBe(false);
  });
});

describe("idempotency-aware recovery", () => {
  it("replays only registered idempotent tools within their attempt budget", () => {
    expect(canReplayStep("memory.search", 1, 3)).toBe(true);
    expect(canReplayStep("memory.save", 1, 3)).toBe(false);
    expect(canReplayStep("missing.tool", 1, 3)).toBe(false);
    expect(canReplayStep("memory.search", 3, 3)).toBe(false);
    expect(canReplayStep(null, 0, 3)).toBe(false);
  });
});
