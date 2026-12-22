use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ids::*;

// ---------------------------------------------------------------------------
// Conversation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

impl Role {
    pub fn as_str(&self) -> &'static str {
        match self {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
            Role::Tool => "tool",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "system" => Role::System,
            "assistant" => Role::Assistant,
            "tool" => Role::Tool,
            _ => Role::User,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageStatus {
    Complete,
    Streaming,
    Failed,
}

impl MessageStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            MessageStatus::Complete => "complete",
            MessageStatus::Streaming => "streaming",
            MessageStatus::Failed => "failed",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "streaming" => MessageStatus::Streaming,
            "failed" => MessageStatus::Failed,
            _ => MessageStatus::Complete,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub id: AttachmentId,
    pub name: String,
    pub mime: String,
    pub size_bytes: u64,
    /// Path inside the KAAL data directory; never an arbitrary user path.
    pub stored_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: MessageId,
    pub conversation_id: ConversationId,
    pub role: Role,
    pub content: String,
    pub reasoning: Option<String>,
    #[serde(default)]
    pub tool_calls: Vec<ToolCall>,
    pub tool_call_id: Option<String>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    pub model: Option<String>,
    pub provider_id: Option<ProviderId>,
    pub tokens_in: Option<u32>,
    pub tokens_out: Option<u32>,
    pub status: MessageStatus,
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl Message {
    pub fn new(conversation_id: ConversationId, role: Role, content: impl Into<String>) -> Self {
        Self {
            id: MessageId::new(),
            conversation_id,
            role,
            content: content.into(),
            reasoning: None,
            tool_calls: Vec::new(),
            tool_call_id: None,
            attachments: Vec::new(),
            model: None,
            provider_id: None,
            tokens_in: None,
            tokens_out: None,
            status: MessageStatus::Complete,
            error: None,
            created_at: Utc::now(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub id: ConversationId,
    pub title: String,
    pub model: Option<String>,
    pub pinned: bool,
    pub archived: bool,
    pub message_count: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Conversation {
    pub fn new(title: impl Into<String>) -> Self {
        let now = Utc::now();
        Self {
            id: ConversationId::new(),
            title: title.into(),
            model: None,
            pinned: false,
            archived: false,
            message_count: 0,
            created_at: now,
            updated_at: now,
        }
    }
}

// ---------------------------------------------------------------------------
// Providers and models
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    OpenRouter,
    Google,
    Groq,
    Nvidia,
    OpenAi,
    Anthropic,
    OpenAiCompatible,
    Local,
}

impl ProviderKind {
    pub const ALL: [ProviderKind; 8] = [
        ProviderKind::OpenRouter,
        ProviderKind::Google,
        ProviderKind::Groq,
        ProviderKind::Nvidia,
        ProviderKind::OpenAi,
        ProviderKind::Anthropic,
        ProviderKind::OpenAiCompatible,
        ProviderKind::Local,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            ProviderKind::OpenRouter => "openrouter",
            ProviderKind::Google => "google",
            ProviderKind::Groq => "groq",
            ProviderKind::Nvidia => "nvidia",
            ProviderKind::OpenAi => "openai",
            ProviderKind::Anthropic => "anthropic",
            ProviderKind::OpenAiCompatible => "openai_compatible",
            ProviderKind::Local => "local",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "openrouter" => ProviderKind::OpenRouter,
            "google" | "gemini" => ProviderKind::Google,
            "groq" => ProviderKind::Groq,
            "nvidia" => ProviderKind::Nvidia,
            "openai" => ProviderKind::OpenAi,
            "anthropic" => ProviderKind::Anthropic,
            "openai_compatible" => ProviderKind::OpenAiCompatible,
            "local" => ProviderKind::Local,
            _ => return None,
        })
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            ProviderKind::OpenRouter => "OpenRouter",
            ProviderKind::Google => "Google AI Studio",
            ProviderKind::Groq => "Groq",
            ProviderKind::Nvidia => "NVIDIA NIM",
            ProviderKind::OpenAi => "OpenAI",
            ProviderKind::Anthropic => "Anthropic",
            ProviderKind::OpenAiCompatible => "OpenAI-compatible",
            ProviderKind::Local => "Local endpoint",
        }
    }

    pub fn default_base_url(&self) -> &'static str {
        match self {
            ProviderKind::OpenRouter => "https://openrouter.ai/api/v1",
            ProviderKind::Google => "https://generativelanguage.googleapis.com/v1beta",
            ProviderKind::Groq => "https://api.groq.com/openai/v1",
            ProviderKind::Nvidia => "https://integrate.api.nvidia.com/v1",
            ProviderKind::OpenAi => "https://api.openai.com/v1",
            ProviderKind::Anthropic => "https://api.anthropic.com/v1",
            ProviderKind::OpenAiCompatible | ProviderKind::Local => "http://127.0.0.1:1234/v1",
        }
    }

    pub fn supports_model_discovery(&self) -> bool {
        !matches!(self, ProviderKind::Google)
    }

    /// Whether the provider speaks the OpenAI chat-completions dialect.
    pub fn is_openai_dialect(&self) -> bool {
        !matches!(self, ProviderKind::Anthropic | ProviderKind::Google)
    }

    pub fn requires_api_key(&self) -> bool {
        !matches!(self, ProviderKind::OpenAiCompatible | ProviderKind::Local)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    pub id: ProviderId,
    pub kind: ProviderKind,
    pub name: String,
    pub base_url: String,
    /// Name of the credential in the OS credential store. Never the secret itself.
    pub credential_key: Option<String>,
    pub enabled: bool,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl ProviderConfig {
    pub fn new(kind: ProviderKind, name: impl Into<String>) -> Self {
        let now = Utc::now();
        let id = ProviderId::new();
        Self {
            credential_key: Some(format!("provider:{id}")),
            id,
            kind,
            name: name.into(),
            base_url: kind.default_base_url().to_string(),
            enabled: true,
            headers: BTreeMap::new(),
            created_at: now,
            updated_at: now,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelCapabilities {
    pub vision: bool,
    pub tools: bool,
    pub streaming: bool,
    pub json_mode: bool,
    pub reasoning: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LatencyClass {
    Fast,
    Balanced,
    Slow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelSource {
    Builtin,
    Discovered,
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub provider_id: ProviderId,
    /// Provider-specific model slug, e.g. `anthropic/claude-sonnet-4`.
    pub model_id: String,
    pub display_name: String,
    pub context_window: u32,
    pub max_output_tokens: u32,
    pub input_cost_per_mtok: f64,
    pub output_cost_per_mtok: f64,
    pub capabilities: ModelCapabilities,
    pub latency_class: LatencyClass,
    /// Subjective capability scores in the 0..100 range.
    pub coding_score: u8,
    pub reasoning_score: u8,
    pub source: ModelSource,
    pub enabled: bool,
    pub last_seen_at: Option<DateTime<Utc>>,
}

impl ModelInfo {
    pub fn estimated_cost(&self, input_tokens: u32, output_tokens: u32) -> f64 {
        (input_tokens as f64 / 1_000_000.0) * self.input_cost_per_mtok
            + (output_tokens as f64 / 1_000_000.0) * self.output_cost_per_mtok
    }
}

// ---------------------------------------------------------------------------
// Tasks and tools
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentMode {
    Ask,
    Plan,
    Execute,
    Autonomous,
}

impl AgentMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            AgentMode::Ask => "ask",
            AgentMode::Plan => "plan",
            AgentMode::Execute => "execute",
            AgentMode::Autonomous => "autonomous",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "plan" => AgentMode::Plan,
            "execute" => AgentMode::Execute,
            "autonomous" => AgentMode::Autonomous,
            _ => AgentMode::Ask,
        }
    }

    /// Whether the loop may run tools without a fresh approval per step.
    pub fn may_execute(&self) -> bool {
        !matches!(self, AgentMode::Ask)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,
    Planning,
    AwaitingApproval,
    Running,
    Verifying,
    Completed,
    Failed,
    Cancelled,
}

impl TaskStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            TaskStatus::Pending => "pending",
            TaskStatus::Planning => "planning",
            TaskStatus::AwaitingApproval => "awaiting_approval",
            TaskStatus::Running => "running",
            TaskStatus::Verifying => "verifying",
            TaskStatus::Completed => "completed",
            TaskStatus::Failed => "failed",
            TaskStatus::Cancelled => "cancelled",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "planning" => TaskStatus::Planning,
            "awaiting_approval" => TaskStatus::AwaitingApproval,
            "running" => TaskStatus::Running,
            "verifying" => TaskStatus::Verifying,
            "completed" => TaskStatus::Completed,
            "failed" => TaskStatus::Failed,
            "cancelled" => TaskStatus::Cancelled,
            _ => TaskStatus::Pending,
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Cancelled
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Pending,
    Running,
    Succeeded,
    Failed,
    Skipped,
    Cancelled,
    AwaitingApproval,
}

impl StepStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            StepStatus::Pending => "pending",
            StepStatus::Running => "running",
            StepStatus::Succeeded => "succeeded",
            StepStatus::Failed => "failed",
            StepStatus::Skipped => "skipped",
            StepStatus::Cancelled => "cancelled",
            StepStatus::AwaitingApproval => "awaiting_approval",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "running" => StepStatus::Running,
            "succeeded" => StepStatus::Succeeded,
            "failed" => StepStatus::Failed,
            "skipped" => StepStatus::Skipped,
            "cancelled" => StepStatus::Cancelled,
            "awaiting_approval" => StepStatus::AwaitingApproval,
            _ => StepStatus::Pending,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: TaskId,
    pub conversation_id: Option<ConversationId>,
    pub objective: String,
    pub mode: AgentMode,
    pub status: TaskStatus,
    pub summary: Option<String>,
    pub result: Option<String>,
    pub error: Option<String>,
    pub total_steps: u32,
    pub completed_steps: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl Task {
    pub fn new(objective: impl Into<String>, mode: AgentMode) -> Self {
        let now = Utc::now();
        Self {
            id: TaskId::new(),
            conversation_id: None,
            objective: objective.into(),
            mode,
            status: TaskStatus::Pending,
            summary: None,
            result: None,
            error: None,
            total_steps: 0,
            completed_steps: 0,
            created_at: now,
            updated_at: now,
            completed_at: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskStep {
    pub id: StepId,
    pub task_id: TaskId,
    pub index: u32,
    pub title: String,
    pub tool: String,
    pub arguments: Value,
    pub status: StepStatus,
    pub result: Option<String>,
    pub error: Option<String>,
    pub attempts: u32,
    pub verification: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
}

impl TaskStep {
    pub fn new(
        task_id: TaskId,
        index: u32,
        title: impl Into<String>,
        tool: impl Into<String>,
    ) -> Self {
        Self {
            id: StepId::new(),
            task_id,
            index,
            title: title.into(),
            tool: tool.into(),
            arguments: Value::Object(Default::default()),
            status: StepStatus::Pending,
            result: None,
            error: None,
            attempts: 0,
            verification: None,
            started_at: None,
            finished_at: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
    Critical,
}

impl RiskLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            RiskLevel::Low => "low",
            RiskLevel::Medium => "medium",
            RiskLevel::High => "high",
            RiskLevel::Critical => "critical",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "low" => RiskLevel::Low,
            "medium" => RiskLevel::Medium,
            "high" => RiskLevel::High,
            "critical" => RiskLevel::Critical,
            _ => RiskLevel::Medium,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCategory {
    Memory,
    Filesystem,
    Shell,
    Web,
    Computer,
    Browser,
    Mcp,
    Integration,
    Automation,
    Voice,
    System,
}

impl ToolCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            ToolCategory::Memory => "memory",
            ToolCategory::Filesystem => "filesystem",
            ToolCategory::Shell => "shell",
            ToolCategory::Web => "web",
            ToolCategory::Computer => "computer",
            ToolCategory::Browser => "browser",
            ToolCategory::Mcp => "mcp",
            ToolCategory::Integration => "integration",
            ToolCategory::Automation => "automation",
            ToolCategory::Voice => "voice",
            ToolCategory::System => "system",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolSource {
    Builtin,
    Mcp,
    Integration,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    pub category: ToolCategory,
    pub risk: RiskLevel,
    pub requires_approval: bool,
    pub source: ToolSource,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolResult {
    pub call_id: String,
    pub name: String,
    pub ok: bool,
    pub content: String,
    pub error: Option<String>,
    pub duration_ms: u64,
    pub truncated: bool,
}

impl ToolResult {
    pub fn success(
        call_id: impl Into<String>,
        name: impl Into<String>,
        content: impl Into<String>,
        duration_ms: u64,
    ) -> Self {
        Self {
            call_id: call_id.into(),
            name: name.into(),
            ok: true,
            content: content.into(),
            error: None,
            duration_ms,
            truncated: false,
        }
    }

    pub fn failure(
        call_id: impl Into<String>,
        name: impl Into<String>,
        error: impl Into<String>,
        duration_ms: u64,
    ) -> Self {
        let error = error.into();
        Self {
            call_id: call_id.into(),
            name: name.into(),
            ok: false,
            content: String::new(),
            error: Some(error),
            duration_ms,
            truncated: false,
        }
    }
}

// ---------------------------------------------------------------------------
// Memory
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryKind {
    Working,
    Episodic,
    Semantic,
    Preference,
    Procedural,
}

impl MemoryKind {
    pub const ALL: [MemoryKind; 5] = [
        MemoryKind::Working,
        MemoryKind::Episodic,
        MemoryKind::Semantic,
        MemoryKind::Preference,
        MemoryKind::Procedural,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            MemoryKind::Working => "working",
            MemoryKind::Episodic => "episodic",
            MemoryKind::Semantic => "semantic",
            MemoryKind::Preference => "preference",
            MemoryKind::Procedural => "procedural",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "working" => MemoryKind::Working,
            "episodic" => MemoryKind::Episodic,
            "semantic" => MemoryKind::Semantic,
            "preference" => MemoryKind::Preference,
            "procedural" => MemoryKind::Procedural,
            _ => return None,
        })
    }

    /// Working memory is short-lived; the rest persists until superseded.
    pub fn default_ttl_hours(&self) -> Option<i64> {
        match self {
            MemoryKind::Working => Some(24),
            MemoryKind::Episodic => Some(24 * 180),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryItem {
    pub id: MemoryId,
    pub kind: MemoryKind,
    pub content: String,
    pub summary: Option<String>,
    pub source_conversation_id: Option<ConversationId>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub importance: f32,
    pub confidence: f32,
    pub content_hash: String,
    pub access_count: u32,
    pub superseded_by: Option<MemoryId>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_accessed_at: Option<DateTime<Utc>>,
}

// ---------------------------------------------------------------------------
// Permissions and approvals
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionCategory {
    Screenshot,
    ReadOnly,
    FileModify,
    AppLaunch,
    InputControl,
    Admin,
    Network,
    Mcp,
    Browser,
    Voice,
    SecretAccess,
    Shell,
}

impl PermissionCategory {
    pub const ALL: [PermissionCategory; 12] = [
        PermissionCategory::Screenshot,
        PermissionCategory::ReadOnly,
        PermissionCategory::FileModify,
        PermissionCategory::AppLaunch,
        PermissionCategory::InputControl,
        PermissionCategory::Admin,
        PermissionCategory::Network,
        PermissionCategory::Mcp,
        PermissionCategory::Browser,
        PermissionCategory::Voice,
        PermissionCategory::SecretAccess,
        PermissionCategory::Shell,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            PermissionCategory::Screenshot => "screenshot",
            PermissionCategory::ReadOnly => "read_only",
            PermissionCategory::FileModify => "file_modify",
            PermissionCategory::AppLaunch => "app_launch",
            PermissionCategory::InputControl => "input_control",
            PermissionCategory::Admin => "admin",
            PermissionCategory::Network => "network",
            PermissionCategory::Mcp => "mcp",
            PermissionCategory::Browser => "browser",
            PermissionCategory::Voice => "voice",
            PermissionCategory::SecretAccess => "secret_access",
            PermissionCategory::Shell => "shell",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_str() == value)
    }

    pub fn default_risk(&self) -> RiskLevel {
        match self {
            PermissionCategory::ReadOnly
            | PermissionCategory::Voice
            | PermissionCategory::Network
            | PermissionCategory::Screenshot => RiskLevel::Low,
            PermissionCategory::FileModify
            | PermissionCategory::AppLaunch
            | PermissionCategory::Browser
            | PermissionCategory::Mcp => RiskLevel::Medium,
            PermissionCategory::InputControl | PermissionCategory::Shell => RiskLevel::High,
            PermissionCategory::Admin | PermissionCategory::SecretAccess => RiskLevel::Critical,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionDecision {
    Allow,
    Deny,
    Ask,
}

impl PermissionDecision {
    pub fn as_str(&self) -> &'static str {
        match self {
            PermissionDecision::Allow => "allow",
            PermissionDecision::Deny => "deny",
            PermissionDecision::Ask => "ask",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "allow" => PermissionDecision::Allow,
            "deny" => PermissionDecision::Deny,
            _ => PermissionDecision::Ask,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRule {
    pub id: RuleId,
    pub category: PermissionCategory,
    /// Glob matched against the tool name or resource path.
    pub pattern: String,
    pub decision: PermissionDecision,
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl PermissionRule {
    pub fn new(
        category: PermissionCategory,
        pattern: impl Into<String>,
        decision: PermissionDecision,
    ) -> Self {
        Self {
            id: RuleId::new(),
            category,
            pattern: pattern.into(),
            decision,
            note: None,
            created_at: Utc::now(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    Pending,
    Approved,
    Denied,
    Expired,
}

impl ApprovalStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            ApprovalStatus::Pending => "pending",
            ApprovalStatus::Approved => "approved",
            ApprovalStatus::Denied => "denied",
            ApprovalStatus::Expired => "expired",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRequest {
    pub id: ApprovalId,
    pub task_id: Option<TaskId>,
    pub step_id: Option<StepId>,
    pub tool: String,
    pub arguments: Value,
    pub category: PermissionCategory,
    pub risk: RiskLevel,
    pub summary: String,
    /// Hash over tool + canonical arguments; approval is bound to exactly this action.
    pub action_hash: String,
    pub status: ApprovalStatus,
    pub created_at: DateTime<Utc>,
    pub decided_at: Option<DateTime<Utc>>,
}

// ---------------------------------------------------------------------------
// MCP, integrations, automations, logs, settings
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpTransport {
    Stdio,
    Http,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerConfig {
    pub id: McpServerId,
    pub name: String,
    pub transport: McpTransport,
    /// Command for stdio servers.
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    /// URL for streamable HTTP servers.
    pub url: Option<String>,
    pub credential_key: Option<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    pub enabled: bool,
    pub trusted: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationKind {
    WhatsApp,
    GoogleDrive,
    GoogleCalendar,
    Gmail,
    GitHub,
    MongoDb,
    PostgreSql,
    OneDrive,
    Dropbox,
    GoogleSheets,
    RestApi,
}

impl IntegrationKind {
    pub const ALL: [IntegrationKind; 11] = [
        IntegrationKind::WhatsApp,
        IntegrationKind::GoogleDrive,
        IntegrationKind::GoogleCalendar,
        IntegrationKind::Gmail,
        IntegrationKind::GitHub,
        IntegrationKind::MongoDb,
        IntegrationKind::PostgreSql,
        IntegrationKind::OneDrive,
        IntegrationKind::Dropbox,
        IntegrationKind::GoogleSheets,
        IntegrationKind::RestApi,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            IntegrationKind::WhatsApp => "whatsapp",
            IntegrationKind::GoogleDrive => "google_drive",
            IntegrationKind::GoogleCalendar => "google_calendar",
            IntegrationKind::Gmail => "gmail",
            IntegrationKind::GitHub => "github",
            IntegrationKind::MongoDb => "mongodb",
            IntegrationKind::PostgreSql => "postgresql",
            IntegrationKind::OneDrive => "onedrive",
            IntegrationKind::Dropbox => "dropbox",
            IntegrationKind::GoogleSheets => "google_sheets",
            IntegrationKind::RestApi => "rest_api",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == value)
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            IntegrationKind::WhatsApp => "WhatsApp Business",
            IntegrationKind::GoogleDrive => "Google Drive",
            IntegrationKind::GoogleCalendar => "Google Calendar",
            IntegrationKind::Gmail => "Gmail",
            IntegrationKind::GitHub => "GitHub",
            IntegrationKind::MongoDb => "MongoDB",
            IntegrationKind::PostgreSql => "PostgreSQL",
            IntegrationKind::OneDrive => "OneDrive",
            IntegrationKind::Dropbox => "Dropbox",
            IntegrationKind::GoogleSheets => "Google Sheets",
            IntegrationKind::RestApi => "Custom REST API",
        }
    }

    pub fn auth_kind(&self) -> AuthKind {
        match self {
            IntegrationKind::Gmail
            | IntegrationKind::GoogleDrive
            | IntegrationKind::GoogleCalendar
            | IntegrationKind::GoogleSheets
            | IntegrationKind::OneDrive
            | IntegrationKind::Dropbox => AuthKind::OAuth2,
            IntegrationKind::WhatsApp | IntegrationKind::GitHub | IntegrationKind::RestApi => {
                AuthKind::Token
            }
            IntegrationKind::MongoDb | IntegrationKind::PostgreSql => AuthKind::ConnectionString,
        }
    }

    pub fn required_scopes(&self) -> &'static [&'static str] {
        match self {
            IntegrationKind::Gmail => &["https://www.googleapis.com/auth/gmail.modify"],
            IntegrationKind::GoogleDrive => &["https://www.googleapis.com/auth/drive.readonly"],
            IntegrationKind::GoogleCalendar => &["https://www.googleapis.com/auth/calendar"],
            IntegrationKind::GoogleSheets => &["https://www.googleapis.com/auth/spreadsheets"],
            IntegrationKind::OneDrive => &["Files.ReadWrite", "offline_access"],
            IntegrationKind::Dropbox => &["files.content.write", "files.metadata.read"],
            _ => &[],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthKind {
    OAuth2,
    Token,
    ConnectionString,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationConfig {
    pub id: IntegrationId,
    pub kind: IntegrationKind,
    pub display_name: String,
    /// Non-secret configuration (base URL, account id, tenant, database name...).
    #[serde(default)]
    pub settings: BTreeMap<String, String>,
    pub credential_key: Option<String>,
    pub enabled: bool,
    pub connected: bool,
    pub last_checked_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AutomationTrigger {
    Manual,
    Schedule {
        cron: String,
        timezone: Option<String>,
    },
    Event {
        source: String,
        key: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Pending,
    Running,
    Succeeded,
    Failed,
    Cancelled,
    Skipped,
}

impl RunStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            RunStatus::Pending => "pending",
            RunStatus::Running => "running",
            RunStatus::Succeeded => "succeeded",
            RunStatus::Failed => "failed",
            RunStatus::Cancelled => "cancelled",
            RunStatus::Skipped => "skipped",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "running" => RunStatus::Running,
            "succeeded" => RunStatus::Succeeded,
            "failed" => RunStatus::Failed,
            "cancelled" => RunStatus::Cancelled,
            "skipped" => RunStatus::Skipped,
            _ => RunStatus::Pending,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowStep {
    pub id: String,
    pub title: String,
    pub tool: String,
    pub arguments: Value,
    /// Optional condition evaluated against prior step outputs.
    pub condition: Option<String>,
    pub retries: u32,
    pub continue_on_error: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationJob {
    pub id: AutomationId,
    pub name: String,
    pub description: Option<String>,
    pub trigger: AutomationTrigger,
    pub steps: Vec<WorkflowStep>,
    pub enabled: bool,
    pub last_run_at: Option<DateTime<Utc>>,
    pub next_run_at: Option<DateTime<Utc>>,
    pub last_status: Option<RunStatus>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationRun {
    pub id: RunId,
    pub job_id: AutomationId,
    pub status: RunStatus,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub output: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionLogEntry {
    pub id: i64,
    pub kind: String,
    pub actor: String,
    pub summary: String,
    pub detail: Option<String>,
    pub task_id: Option<TaskId>,
    pub success: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub id: AuditId,
    pub action: String,
    pub category: PermissionCategory,
    pub target: Option<String>,
    pub outcome: String,
    pub detail: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoutingMode {
    Automatic,
    Manual,
    Economy,
    Quality,
}

impl RoutingMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            RoutingMode::Automatic => "automatic",
            RoutingMode::Manual => "manual",
            RoutingMode::Economy => "economy",
            RoutingMode::Quality => "quality",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "manual" => RoutingMode::Manual,
            "economy" => RoutingMode::Economy,
            "quality" => RoutingMode::Quality,
            _ => RoutingMode::Automatic,
        }
    }
}

/// Voice settings. Every field is `serde(default)` so settings written by an
/// older build keep loading after an upgrade instead of resetting to defaults.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VoicePreferences {
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    /// `browser` (Web Speech in the webview), `local-whisper` (whisper.cpp) or
    /// `openai-whisper`.
    pub stt_provider: String,
    /// `browser` (installed Windows voices) or `openai-tts`.
    pub tts_provider: String,
    pub tts_voice: Option<String>,
    pub wake_word: Option<String>,
    pub push_to_talk: bool,
    pub hands_free: bool,
    pub barge_in: bool,
    pub speech_rate: f32,
    /// 0.0–1.0 playback volume applied by the webview.
    pub volume: f32,
    /// Speak assistant replies in Chat as well as Live Talk.
    pub auto_speak: bool,
    /// Path to a `whisper-cli` binary; empty means auto-detect on `PATH`.
    pub local_stt_binary: Option<String>,
    /// Path to a ggml/gguf model for the local transcriber.
    pub local_stt_model: Option<String>,
}

impl Default for VoicePreferences {
    fn default() -> Self {
        Self {
            input_device: None,
            output_device: None,
            stt_provider: "browser".into(),
            tts_provider: "browser".into(),
            tts_voice: None,
            wake_word: Some("kaal".into()),
            push_to_talk: true,
            hands_free: false,
            barge_in: true,
            speech_rate: 1.0,
            volume: 1.0,
            auto_speak: false,
            local_stt_binary: None,
            local_stt_model: None,
        }
    }
}

impl VoicePreferences {
    /// Clamp user-supplied numbers into the ranges the players accept.
    pub fn normalize(&mut self) {
        self.speech_rate = if self.speech_rate.is_finite() {
            self.speech_rate.clamp(0.5, 2.0)
        } else {
            1.0
        };
        self.volume = if self.volume.is_finite() {
            self.volume.clamp(0.0, 1.0)
        } else {
            1.0
        };
        if self
            .wake_word
            .as_deref()
            .is_some_and(|w| w.trim().is_empty())
        {
            self.wake_word = None;
        }
        self.wake_word = self
            .wake_word
            .take()
            .map(|word| word.trim().to_lowercase())
            .filter(|word| !word.is_empty());
        self.local_stt_binary = clean_path(self.local_stt_binary.take());
        self.local_stt_model = clean_path(self.local_stt_model.take());
    }
}

fn clean_path(value: Option<String>) -> Option<String> {
    value
        .map(|path| path.trim().to_string())
        .filter(|path| !path.is_empty())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub theme: String,
    pub default_model: Option<String>,
    pub default_provider: Option<ProviderId>,
    pub routing_mode: RoutingMode,
    pub agent_mode: AgentMode,
    pub autonomy_level: u8,
    pub onboarding_complete: bool,
    pub launch_at_startup: bool,
    pub minimize_to_tray: bool,
    pub telemetry_enabled: bool,
    pub sync_enabled: bool,
    pub voice: VoicePreferences,
    pub max_context_tokens: u32,
    pub daily_budget_usd: f64,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "graphite".into(),
            default_model: None,
            default_provider: None,
            routing_mode: RoutingMode::Automatic,
            agent_mode: AgentMode::Execute,
            autonomy_level: 2,
            onboarding_complete: false,
            launch_at_startup: false,
            minimize_to_tray: true,
            telemetry_enabled: false,
            sync_enabled: false,
            voice: VoicePreferences::default(),
            max_context_tokens: 32_000,
            daily_budget_usd: 5.0,
        }
    }
}

// ---------------------------------------------------------------------------
// Sync
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncEntity {
    Conversation,
    Message,
    Memory,
    Setting,
    Automation,
}

impl SyncEntity {
    pub fn as_str(&self) -> &'static str {
        match self {
            SyncEntity::Conversation => "conversation",
            SyncEntity::Message => "message",
            SyncEntity::Memory => "memory",
            SyncEntity::Setting => "setting",
            SyncEntity::Automation => "automation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncOperation {
    Upsert,
    Delete,
}

impl SyncOperation {
    pub fn as_str(&self) -> &'static str {
        match self {
            SyncOperation::Upsert => "upsert",
            SyncOperation::Delete => "delete",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncQueueItem {
    pub id: SyncId,
    pub entity: SyncEntity,
    pub entity_id: String,
    pub operation: SyncOperation,
    pub payload: Value,
    pub revision: i64,
    pub attempts: u32,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_kinds_round_trip() {
        for kind in ProviderKind::ALL {
            assert_eq!(ProviderKind::parse(kind.as_str()), Some(kind));
            assert!(!kind.default_base_url().is_empty());
        }
        assert!(ProviderKind::OpenAi.is_openai_dialect());
        assert!(!ProviderKind::Anthropic.is_openai_dialect());
    }

    #[test]
    fn task_status_terminality() {
        assert!(TaskStatus::Completed.is_terminal());
        assert!(!TaskStatus::Running.is_terminal());
        assert_eq!(TaskStatus::parse("failed"), TaskStatus::Failed);
    }

    #[test]
    fn agent_modes_gate_execution() {
        assert!(!AgentMode::Ask.may_execute());
        assert!(AgentMode::Plan.may_execute());
        assert!(AgentMode::Autonomous.may_execute());
    }

    #[test]
    fn permission_risk_defaults_are_sane() {
        assert_eq!(PermissionCategory::Shell.default_risk(), RiskLevel::High);
        assert_eq!(
            PermissionCategory::Admin.default_risk(),
            RiskLevel::Critical
        );
        assert_eq!(PermissionCategory::ReadOnly.default_risk(), RiskLevel::Low);
    }

    #[test]
    fn model_cost_estimate() {
        let model = ModelInfo {
            provider_id: ProviderId::new(),
            model_id: "x".into(),
            display_name: "X".into(),
            context_window: 1000,
            max_output_tokens: 100,
            input_cost_per_mtok: 3.0,
            output_cost_per_mtok: 15.0,
            capabilities: ModelCapabilities::default(),
            latency_class: LatencyClass::Fast,
            coding_score: 50,
            reasoning_score: 50,
            source: ModelSource::Builtin,
            enabled: true,
            last_seen_at: None,
        };
        let cost = model.estimated_cost(1_000_000, 1_000_000);
        assert!((cost - 18.0).abs() < 1e-9);
    }
}
