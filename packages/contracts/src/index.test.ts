import { describe, expect, it } from "vitest";
import { TASK_STATUSES } from "./index.js";

describe("shared contracts", () => {
  it("includes every supported durable task state", () => {
    expect(TASK_STATUSES).toContain("awaiting_approval");
    expect(TASK_STATUSES).toContain("recovering");
    expect(TASK_STATUSES).toContain("completed");
    expect(new Set(TASK_STATUSES).size).toBe(TASK_STATUSES.length);
  });
});
