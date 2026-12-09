import { describe, expect, it } from "vitest";
import { evaluateCapability, isSameApproval } from "./index.js";

describe("tool permission engine", () => {
  it("denies an ungranted capability", () => {
    expect(evaluateCapability({ capability: "file.delete", environment: "windows_local", risk: "high", grantedCapabilities: [], policyMode: "high_autonomy" }).allowed).toBe(false);
  });
  it("requires explicit approval for high-risk actions", () => {
    const decision = evaluateCapability({ capability: "message.send", environment: "cloud", risk: "high", grantedCapabilities: ["message.send"], policyMode: "high_autonomy" });
    expect(decision.allowed).toBe(true);
    expect(decision.approvalRequired).toBe(true);
  });
  it("blocks shell capabilities on the initial local companion boundary", () => {
    const decision = evaluateCapability({ capability: "shell.run", environment: "windows_local", risk: "high", grantedCapabilities: ["shell.run"], policyMode: "high_autonomy" });
    expect(decision.allowed).toBe(false);
  });
  it("binds approval to the exact proposed action", () => {
    expect(isSameApproval("abc", "abc")).toBe(true);
    expect(isSameApproval("abc", "abd")).toBe(false);
  });
});
