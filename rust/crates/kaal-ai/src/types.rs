//! Provider-neutral chat request/response types.

use kaal_core::{ModelCapabilities, ProviderId, Role, ToolCall};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireMessage {
    pub role: Role,
    pub content: String,
    #[serde(default)]
    pub tool_calls: Vec<ToolCall>,
    pub tool_call_id: Option<String>,
    /// Base64 data URLs or HTTPS URLs for vision-capable models.
    #[serde(default)]
    pub images: Vec<String>,
}

impl WireMessage {
    pub fn text(role: Role, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
            tool_calls: Vec::new(),
            tool_call_id: None,
            images: Vec::new(),
        }
    }

    pub fn tool_result(call_id: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: Role::Tool,
            content: content.into(),
            tool_calls: Vec::new(),
            tool_call_id: Some(call_id.into()),
            images: Vec::new(),
        }
    }

    pub fn assistant_tool_calls(content: impl Into<String>, calls: Vec<ToolCall>) -> Self {
        Self {
            role: Role::Assistant,
            content: content.into(),
            tool_calls: calls,
            tool_call_id: None,
            images: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolSchema {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatRequest {
    pub model: String,
    #[serde(default)]
    pub messages: Vec<WireMessage>,
    pub system: Option<String>,
    #[serde(default)]
    pub tools: Vec<ToolSchema>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
    #[serde(default)]
    pub stream: bool,
    #[serde(default)]
    pub json_mode: bool,
}

impl ChatRequest {
    pub fn new(model: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            messages: Vec::new(),
            system: None,
            tools: Vec::new(),
            temperature: None,
            max_tokens: None,
            stream: false,
            json_mode: false,
        }
    }

    pub fn system(mut self, system: impl Into<String>) -> Self {
        self.system = Some(system.into());
        self
    }

    pub fn message(mut self, message: WireMessage) -> Self {
        self.messages.push(message);
        self
    }

    pub fn tools(mut self, tools: Vec<ToolSchema>) -> Self {
        self.tools = tools;
        self
    }

    pub fn streaming(mut self, stream: bool) -> Self {
        self.stream = stream;
        self
    }

    /// Rough prompt size, used for context-window guards and cost estimates.
    pub fn estimated_prompt_tokens(&self) -> usize {
        let system = self
            .system
            .as_deref()
            .map(kaal_core::text::approx_tokens)
            .unwrap_or(0);
        let messages: usize = self
            .messages
            .iter()
            .map(|m| kaal_core::text::approx_tokens(&m.content) + 4)
            .sum();
        system + messages + 8
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub input_tokens: u32,
    pub output_tokens: u32,
}

impl Usage {
    pub fn total(&self) -> u32 {
        self.input_tokens + self.output_tokens
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatOutcome {
    pub content: String,
    pub reasoning: Option<String>,
    #[serde(default)]
    pub tool_calls: Vec<ToolCall>,
    pub usage: Usage,
    pub model: String,
    pub provider_id: Option<ProviderId>,
    pub finish_reason: Option<String>,
}

impl ChatOutcome {
    pub fn text(model: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            reasoning: None,
            tool_calls: Vec::new(),
            usage: Usage::default(),
            model: model.into(),
            provider_id: None,
            finish_reason: Some("stop".into()),
        }
    }
}

/// Incremental events emitted while a response streams.
#[derive(Debug, Clone)]
pub enum ChatChunk {
    Delta(String),
    Reasoning(String),
    ToolCall(ToolCall),
    Usage(Usage),
    Done { finish_reason: Option<String> },
}

/// Information surfaced in the Settings → Providers screen.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderHealth {
    pub ok: bool,
    pub latency_ms: u64,
    pub detail: String,
    pub model_count: Option<usize>,
}

/// Capabilities a provider advertises for a given model slug.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredModel {
    pub model_id: String,
    pub display_name: String,
    pub context_window: Option<u32>,
    pub capabilities: ModelCapabilities,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_size_estimate_grows_with_content() {
        let small = ChatRequest::new("m").message(WireMessage::text(Role::User, "hi"));
        let large = ChatRequest::new("m").message(WireMessage::text(Role::User, "hi ".repeat(400)));
        assert!(large.estimated_prompt_tokens() > small.estimated_prompt_tokens());
    }

    #[test]
    fn tool_result_messages_carry_call_ids() {
        let msg = WireMessage::tool_result("call_1", "42");
        assert_eq!(msg.role, Role::Tool);
        assert_eq!(msg.tool_call_id.as_deref(), Some("call_1"));
    }
}
