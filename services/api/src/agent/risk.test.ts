import { describe, expect, it } from "vitest";
import { classifyRisk, needsApproval } from "./risk.js";

describe("agent risk classification", () => {
  it("overrides a model low-risk label for outbound communications", () => {
    expect(classifyRisk("Send the message to the customer", "low")).toBe("high");
  });
  it("requires approval for a high-risk proposed action", () => {
    expect(needsApproval("Delete the old project files", false, "low")).toBe(true);
  });
  it("keeps informational research low risk", () => {
    expect(classifyRisk("Compare public documentation and summarize differences", "low")).toBe("low");
  });
});
