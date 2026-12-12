import type { ExecutionEnvironment, RiskLevel } from "@kaal/contracts";

export interface CapabilityRequest {
  capability: string;
  environment: ExecutionEnvironment;
  risk: RiskLevel;
  grantedCapabilities: readonly string[];
  policyMode: "read_only" | "assisted" | "high_autonomy";
  requiresExplicitApproval?: boolean;
}

export interface CapabilityDecision {
  allowed: boolean;
  approvalRequired: boolean;
  reason: string;
}

const READ_ONLY_CAPABILITIES = new Set([
  "memory.search", "calendar.read", "email.read", "file.list", "file.read",
  "browser.navigate", "browser.extract", "device.status", "gmail.read", "calendar.read", "drive.read", "database.read"
]);

/** Backend policy is authoritative; model-generated tool requests never grant themselves access. */
export function evaluateCapability(request: CapabilityRequest): CapabilityDecision {
  if (!request.grantedCapabilities.includes(request.capability)) {
    return { allowed: false, approvalRequired: false, reason: "Capability has not been granted to this workspace or device." };
  }
  if (request.policyMode === "read_only" && !READ_ONLY_CAPABILITIES.has(request.capability)) {
    return { allowed: false, approvalRequired: false, reason: "The current policy allows read-only capabilities only." };
  }
  if (request.environment === "windows_local" && request.capability.startsWith("shell.")) {
    return { allowed: false, approvalRequired: false, reason: "Remote shell execution is not available in the initial companion policy." };
  }
  const approvalRequired = Boolean(request.requiresExplicitApproval) || request.risk === "high" ||
    (request.risk === "medium" && request.policyMode !== "high_autonomy");
  return {
    allowed: true,
    approvalRequired,
    reason: approvalRequired ? "The capability is granted, but this action requires a separate approval." : "The capability is granted by the current policy."
  };
}

export function isSameApproval(proposedActionHash: string, approvedActionHash: string): boolean {
  return proposedActionHash.length > 0 && proposedActionHash === approvedActionHash;
}
