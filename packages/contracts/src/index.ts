export const TASK_STATUSES = [
  "queued", "understanding", "planning", "awaiting_approval", "running",
  "paused", "verifying", "recovering", "completed", "failed", "cancelled", "expired"
] as const;
export type TaskStatus = (typeof TASK_STATUSES)[number];

export type RiskLevel = "low" | "medium" | "high";
export type ExecutionEnvironment = "cloud" | "cloud_browser" | "windows_local";
export type RoutingMode = "auto" | "manual" | "hybrid";
export type MemoryCategory = "profile" | "conversational" | "project" | "task" | "knowledge" | "routine" | "temporary";

export interface PlannedStep {
  title: string;
  description: string;
  risk: RiskLevel;
  environment: ExecutionEnvironment;
  requiresApproval: boolean;
  proposedAction?: string;
  dependsOn: number[];
}

export interface AgentPlan {
  summary: string;
  steps: PlannedStep[];
  limitations: string[];
}

export interface ProviderPublicInfo {
  id: string;
  name: string;
  model: string;
  capabilities: string[];
  enabled: boolean;
  configured: boolean;
}

export interface ApiError {
  success: false;
  error: { code: string; message: string; requestId?: string };
}
