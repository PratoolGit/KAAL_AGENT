export type NavKey =
  | 'home'
  | 'chat'
  | 'live'
  | 'tasks'
  | 'agents'
  | 'computer'
  | 'browser'
  | 'memory'
  | 'integrations'
  | 'mcp'
  | 'automations'
  | 'activity'
  | 'settings';

export interface Snapshot {
  version: string;
  platform: string;
  dataDir: string;
  conversations: number;
  memories: number;
  tools: number;
  providers: number;
  automations: number;
  mcpServers: number;
  integrations: number;
  schedulerRunning: boolean;
  startupSupported: boolean;
  vault: string;
}

export interface ModelRow {
  id: string;
  displayName: string;
  providerId: string;
  contextWindow: number;
  vision: boolean;
  tools: boolean;
  enabled: boolean;
}

export interface ProviderRow {
  id: string;
  kind: string;
  name: string;
  baseUrl: string;
  enabled: boolean;
  hasKey: boolean;
  models: ModelRow[];
}

export interface ProviderKindRow {
  id: string;
  name: string;
  defaultBaseUrl: string;
  requiresKey: boolean;
}

export interface Settings {
  theme: string;
  defaultModel: string | null;
  routingMode: 'automatic' | 'manual' | 'economy' | 'quality';
  agentMode: 'ask' | 'plan' | 'execute' | 'autonomous';
  autonomyLevel: number;
  onboardingComplete: boolean;
  launchAtStartup: boolean;
  minimizeToTray: boolean;
  telemetryEnabled: boolean;
  syncEnabled: boolean;
  maxContextTokens: number;
  dailyBudgetUsd: number;
  voice: {
    inputDevice: string | null;
    outputDevice: string | null;
    sttProvider: string;
    ttsProvider: string;
    ttsVoice: string | null;
    wakeWord: string | null;
    pushToTalk: boolean;
    handsFree: boolean;
    bargeIn: boolean;
    speechRate: number;
    volume: number;
    autoSpeak: boolean;
    localSttBinary: string | null;
    localSttModel: string | null;
  };
}

export interface Bootstrap {
  snapshot: Snapshot;
  settings: Settings;
  providers: ProviderRow[];
  models: ModelRow[];
  toolCount: number;
  capabilities: { platform: string; computer: boolean; credentialManager: boolean };
}

export interface Conversation {
  id: string;
  title: string;
  model: string | null;
  pinned: boolean;
  archived: boolean;
  messageCount: number;
  createdAt: string;
  updatedAt: string;
}

export interface Message {
  id: string;
  conversationId: string;
  role: 'user' | 'assistant' | 'system' | 'tool';
  content: string;
  model: string | null;
  status: string;
  createdAt: string;
}

export interface ChatEvent {
  type: 'meta' | 'delta' | 'reasoning' | 'tool_call' | 'usage' | 'done' | 'error' | 'approval';
  conversationId?: string;
  text?: string;
  content?: string;
  message?: string;
  model?: string;
  provider?: string;
  reason?: string;
  mode?: string;
  name?: string;
  arguments?: unknown;
  verification?: string | null;
  taskId?: string;
  status?: string;
  tokensIn?: number;
  tokensOut?: number;
  approval?: ApprovalRow;
}

export interface MemoryRow {
  id: string;
  kind: string;
  content: string;
  summary: string | null;
  tags: string[];
  importance: number;
  confidence: number;
  createdAt: string;
  updatedAt: string;
  expiresAt: string | null;
}

export interface TaskRow {
  id: string;
  objective: string;
  mode: string;
  status: string;
  createdAt: string;
  updatedAt: string;
  error: string | null;
}

export interface TaskStep {
  id: string;
  taskId: string;
  index: number;
  title: string;
  tool: string | null;
  status: string;
  result: string | null;
  error: string | null;
  startedAt: string | null;
  finishedAt: string | null;
}

export interface ToolRow {
  name: string;
  description: string;
  category: string;
  risk: string;
  requiresApproval: boolean;
  source: string;
}

export interface AutomationRow {
  id: string;
  name: string;
  description: string | null;
  trigger: { type: string; cron?: string; timezone?: string; source?: string; key?: string };
  steps: WorkflowStep[];
  enabled: boolean;
  lastRunAt: string | null;
  nextRunAt: string | null;
  lastStatus: string | null;
}

export interface WorkflowStep {
  id: string;
  title: string;
  tool: string;
  arguments: Record<string, unknown>;
  condition: string | null;
  retries: number;
  continueOnError: boolean;
}

export interface McpRow {
  id: string;
  name: string;
  transport: 'stdio' | 'http';
  command: string | null;
  args: string[];
  url: string | null;
  enabled: boolean;
  trusted: boolean;
  running: boolean;
  toolCount: number;
}

export interface IntegrationCatalogRow {
  kind: string;
  name: string;
  description: string;
  auth: string;
  settings: string[];
}

export type IntegrationStatus = 'connected' | 'disconnected' | 'expired' | 'error' | 'disabled' | 'connecting';

export interface IntegrationRow {
  id: string;
  kind: string;
  name: string;
  enabled: boolean;
  connected: boolean;
  status: IntegrationStatus;
  settings: Record<string, string>;
  lastError: string | null;
  lastCheckedAt: string | null;
  hasCredential: boolean;
  actions: string[];
  createdAt: string;
}

export interface OAuthProviderRow {
  kind: string;
  name: string;
  scopes: string[];
}

/** One permission row in the Google account panel. */
export interface GooglePermissionRow {
  scope: string;
  label: string;
  granted: boolean;
  service: string | null;
}

export type GoogleServiceStatus =
  | 'not_authorized'
  | 'authorized'
  | 'connected'
  | 'disconnected'
  | 'expired'
  | 'error'
  | 'disabled';

export interface GoogleServiceRow {
  kind: string;
  name: string;
  description: string;
  scopes: string[];
  authorized: boolean;
  connected: boolean;
  status: GoogleServiceStatus;
  actions: string[];
  integrationId: string | null;
  lastError: string | null;
}

export interface GoogleAccountRow {
  configured: boolean;
  clientId: string | null;
  clientSource: 'saved' | 'environment' | 'file' | null;
  hasClientSecret: boolean;
  configError: string | null;
  connected: boolean;
  status: 'connected' | 'expired' | 'error' | 'disconnected';
  email: string | null;
  name: string | null;
  picture: string | null;
  scopes: string[];
  permissions: GooglePermissionRow[];
  services: GoogleServiceRow[];
  connectedAt: string | null;
  checkedAt: string | null;
  lastError: string | null;
  permissionsUrl: string;
}

export interface GoogleClientRow {
  configured: boolean;
  clientId: string | null;
  source: 'saved' | 'environment' | 'file' | null;
  hasSecret: boolean;
  error: string | null;
}

export type GoogleFlowStatus = 'pending' | 'succeeded' | 'cancelled' | 'timed_out' | 'error';

export interface GoogleFlowRow {
  id: string;
  status: GoogleFlowStatus;
  purpose: string;
  email: string | null;
  services: string[];
  error: string | null;
  openError: string | null;
  authUrl: string;
  redirectUri: string;
  startedAt: string;
}

export interface GoogleDisconnectRow {
  revoked: boolean;
  revokeError: string | null;
  services: string[];
  account: GoogleAccountRow;
}

export interface ActivityRow {
  id: number;
  kind: string;
  actor: string;
  summary: string;
  detail: string | null;
  success: boolean;
  createdAt: string;
}

export interface AuditRow {
  id: string;
  action: string;
  category: string;
  target: string | null;
  outcome: string;
  detail: string | null;
  createdAt: string;
}

/** A specialized agent role exposed by the backend. */
export interface AgentRoleRow {
  id: string;
  name: string;
  tagline: string;
  description: string;
  tools: string[];
  categories: string[];
  maxSteps: number;
  writes: boolean;
}

/** A pending or decided tool approval request. */
export interface ApprovalRow {
  id: string;
  taskId: string | null;
  stepId: string | null;
  tool: string;
  arguments: Record<string, unknown>;
  category: string;
  risk: string;
  summary: string;
  actionHash: string;
  status: 'pending' | 'approved' | 'denied' | string;
  createdAt: string;
  decidedAt: string | null;
}

/** One speech provider reported by the Rust core (camelCase). */
export interface VoiceProviderInfo {
  id: string;
  name: string;
  kind: string;
  requiresKey: boolean;
  available: boolean;
  origin: string;
  detail: string;
}

/** Voice capabilities returned by GET /api/voice/status (camelCase). */
export interface BackendVoiceCapabilities {
  providers: VoiceProviderInfo[];
  freeStt: boolean;
  freeTts: boolean;
  local: { available: boolean; detail: string; binary: string | null; model: string | null };
  sttProvider: string;
  ttsProvider: string;
  note: string;
}

export interface ComputerTool {
  name: string;
  risk: string;
  requiresApproval: boolean;
}

export interface ComputerStatus {
  platform: string;
  available: boolean;
  backend: string;
  tools: ComputerTool[];
}

export interface ComputerWindow {
  handle: number;
  title: string;
  className: string;
  processId: number;
  visible: boolean;
}

export interface ComputerScreenshot {
  width: number;
  height: number;
  dataUrl: string;
  capturedAt: string;
}

export interface EmergencyStopResponse {
  stopped: boolean;
  cancelledRuns: number;
  stoppedMcpServers: number;
}

export interface AgentControlStatus {
  paused: boolean;
  takeover: boolean;
  activeRuns: number;
}

export interface BrowserStatus {
  chromePath: string | null;
  chromeFound: boolean;
  active: boolean;
  debugPort: number | null;
}

export interface BrowserOpenResult {
  title: string;
  url: string;
  snapshot: string;
  consequential: boolean;
}

export interface System1RouteResult {
  decision: 'fast' | 'escalate';
  intent?: unknown;
  confidence?: number;
  reason: string;
}

