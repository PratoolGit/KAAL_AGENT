import type { RiskLevel } from "@kaal/contracts";

const HIGH_RISK = /\b(send|message|email|whatsapp|publish|post|delete|remove|erase|wipe|payment|pay|purchase|buy|transfer|refund|password|security|account|format|execute|run script|shell|administrator|grant access|revoke access|submit|book|order)\b/i;
const MEDIUM_RISK = /\b(edit|modify|update|write|move|rename|upload|download|install|configure|change|create file|create event)\b/i;

/** Conservative server-side classification. Model-supplied risk labels are never trusted alone. */
export function classifyRisk(text: string, modelRisk: RiskLevel): RiskLevel {
  if (HIGH_RISK.test(text) || modelRisk === "high") return "high";
  if (MEDIUM_RISK.test(text) || modelRisk === "medium") return "medium";
  return "low";
}

export function needsApproval(text: string, modelRequiresApproval: boolean, modelRisk: RiskLevel): boolean {
  return modelRequiresApproval || classifyRisk(text, modelRisk) === "high";
}
