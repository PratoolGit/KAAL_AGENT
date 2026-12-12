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
  it("allows Gmail and Calendar reads in read-only mode", () => {
    for (const capability of ["gmail.read", "calendar.read"]) {
      expect(evaluateCapability({ capability, environment: "cloud", risk: "low", grantedCapabilities: [capability], policyMode: "read_only" }).allowed).toBe(true);
    }
  });
  it("allows only explicitly granted database reads in read-only mode", () => {
    expect(evaluateCapability({ capability: "database.read", environment: "cloud", risk: "low", grantedCapabilities: ["database.read"], policyMode: "read_only" }).allowed).toBe(true);
    expect(evaluateCapability({ capability: "database.write", environment: "cloud", risk: "high", grantedCapabilities: ["database.write"], policyMode: "read_only" }).allowed).toBe(false);
  });
  it("still blocks Gmail writes in read-only mode", () => {
    expect(evaluateCapability({ capability: "gmail.send", environment: "cloud", risk: "high", grantedCapabilities: ["gmail.send"], policyMode: "read_only" }).allowed).toBe(false);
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
