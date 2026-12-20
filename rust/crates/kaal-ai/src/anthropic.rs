//! Anthropic Messages API (native dialect, not OpenAI-compatible).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use futures_util::StreamExt;
use kaal_core::{
    HttpRequest, HttpTransport, KaalError, ModelCapabilities, ProviderConfig, ProviderId,
    ProviderKind, Result, Role, ToolCall,
};
use kaal_security::SecretString;
use serde_json::{Value, json};

use crate::ChatProvider;
use crate::catalog;
use crate::sse::SseDecoder;
use crate::types::{
    ChatChunk, ChatOutcome, ChatRequest, DiscoveredModel, ProviderHealth, Usage, WireMessage,
};

const ANTHROPIC_VERSION: &str = "2023-06-01";

pub struct AnthropicProvider {
    transport: Arc<dyn HttpTransport>,
    config: ProviderConfig,
    api_key: SecretString,
}

impl AnthropicProvider {
    pub fn new(
        transport: Arc<dyn HttpTransport>,
        config: ProviderConfig,
        api_key: SecretString,
    ) -> Self {
        Self {
            transport,
            config,
            api_key,
        }
    }

    fn base(&self) -> String {
        self.config.base_url.trim_end_matches('/').to_string()
    }

    fn authorize(&self, request: HttpRequest) -> HttpRequest {
        let mut request = request
            .header("x-api-key", self.api_key.expose())
            .header("anthropic-version", ANTHROPIC_VERSION);
        for (name, value) in &self.config.headers {
            request = request.header(name.clone(), value.clone());
        }
        request
    }

    pub fn build_body(&self, request: &ChatRequest, stream: bool) -> Value {
        let messages: Vec<Value> = request.messages.iter().filter_map(encode_message).collect();
        let mut body = json!({
            "model": request.model,
            "max_tokens": request.max_tokens.unwrap_or(4_096),
            "messages": messages,
            "stream": stream,
        });
        if let Some(system) = &request.system {
            body["system"] = json!(system);
        }
        if !request.tools.is_empty() {
            body["tools"] = Value::Array(
                request
                    .tools
                    .iter()
                    .map(|tool| {
                        json!({
                            "name": tool.name,
                            "description": tool.description,
                            "input_schema": tool.input_schema,
                        })
                    })
                    .collect(),
            );
        }
        if let Some(temperature) = request.temperature {
            body["temperature"] = json!(temperature);
        }
        body
    }

    async fn send_once(&self, request: ChatRequest) -> Result<ChatOutcome> {
        let body = self.build_body(&request, false);
        let http = self.authorize(HttpRequest::post_json(
            format!("{}/messages", self.base()),
            body,
        ));
        let response = self.transport.execute(http).await?;
        if !response.is_success() {
            return Err(crate::errors::normalize_http_error(
                response.status,
                &response.text(),
            ));
        }
        let value = response.json()?;
        if let Some(error) = value.get("error") {
            let message = error
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("anthropic error");
            return Err(KaalError::Provider(message.to_string()));
        }
        let blocks = value
            .get("content")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let mut content = String::new();
        let mut reasoning = String::new();
        let mut tool_calls = Vec::new();
        for block in blocks {
            match block.get("type").and_then(|v| v.as_str()) {
                Some("text") => content.push_str(
                    block
                        .get("text")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default(),
                ),
                Some("thinking") => reasoning.push_str(
                    block
                        .get("thinking")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default(),
                ),
                Some("tool_use") => tool_calls.push(ToolCall {
                    id: block
                        .get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    name: block
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    arguments: block.get("input").cloned().unwrap_or_else(|| json!({})),
                }),
                _ => {}
            }
        }
        Ok(ChatOutcome {
            content,
            reasoning: (!reasoning.is_empty()).then_some(reasoning),
            tool_calls,
            usage: Usage {
                input_tokens: value
                    .pointer("/usage/input_tokens")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u32,
                output_tokens: value
                    .pointer("/usage/output_tokens")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u32,
            },
            model: request.model,
            provider_id: Some(self.config.id),
            finish_reason: value
                .get("stop_reason")
                .and_then(|v| v.as_str())
                .map(str::to_string),
        })
    }

    async fn send_streaming(
        &self,
        request: ChatRequest,
        sink: &mut (dyn FnMut(ChatChunk) + Send),
    ) -> Result<ChatOutcome> {
        let body = self.build_body(&request, true);
        let http = self.authorize(HttpRequest::post_json(
            format!("{}/messages", self.base()),
            body,
        ));
        let (_, mut stream) = self.transport.execute_stream(http).await?;
        let mut decoder = SseDecoder::new();
        let mut content = String::new();
        let mut reasoning = String::new();
        let mut usage = Usage::default();
        let mut finish_reason = None;
        // index -> (id, name, json buffer)
        let mut tool_blocks: BTreeMap<u64, (String, String, String)> = BTreeMap::new();

        while let Some(chunk) = stream.next().await {
            let bytes = chunk?;
            for event in decoder.feed(&bytes) {
                let Ok(value) = serde_json::from_str::<Value>(&event.data) else {
                    continue;
                };
                match event.event.as_deref().unwrap_or("") {
                    "error" => {
                        let message = value
                            .pointer("/error/message")
                            .and_then(|v| v.as_str())
                            .unwrap_or("anthropic stream error");
                        return Err(KaalError::Provider(message.to_string()));
                    }
                    "message_start" => {
                        usage.input_tokens = value
                            .pointer("/message/usage/input_tokens")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0) as u32;
                    }
                    "content_block_start" => {
                        if let Some(block) = value.get("content_block") {
                            if block.get("type").and_then(|v| v.as_str()) == Some("tool_use") {
                                let index =
                                    value.get("index").and_then(|v| v.as_u64()).unwrap_or(0);
                                tool_blocks.insert(
                                    index,
                                    (
                                        block
                                            .get("id")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or_default()
                                            .to_string(),
                                        block
                                            .get("name")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or_default()
                                            .to_string(),
                                        String::new(),
                                    ),
                                );
                            }
                        }
                    }
                    "content_block_delta" => {
                        let delta = value.get("delta").cloned().unwrap_or(Value::Null);
                        match delta.get("type").and_then(|v| v.as_str()) {
                            Some("text_delta") => {
                                if let Some(text) = delta.get("text").and_then(|v| v.as_str()) {
                                    content.push_str(text);
                                    sink(ChatChunk::Delta(text.to_string()));
                                }
                            }
                            Some("thinking_delta") => {
                                if let Some(text) = delta.get("thinking").and_then(|v| v.as_str()) {
                                    reasoning.push_str(text);
                                    sink(ChatChunk::Reasoning(text.to_string()));
                                }
                            }
                            Some("input_json_delta") => {
                                let index =
                                    value.get("index").and_then(|v| v.as_u64()).unwrap_or(0);
                                if let Some(partial) =
                                    delta.get("partial_json").and_then(|v| v.as_str())
                                {
                                    tool_blocks.entry(index).or_default().2.push_str(partial);
                                }
                            }
                            _ => {}
                        }
                    }
                    "message_delta" => {
                        if let Some(stop) =
                            value.pointer("/delta/stop_reason").and_then(|v| v.as_str())
                        {
                            finish_reason = Some(stop.to_string());
                        }
                        if let Some(output) = value
                            .pointer("/usage/output_tokens")
                            .and_then(|v| v.as_u64())
                        {
                            usage.output_tokens = output as u32;
                        }
                    }
                    _ => {}
                }
            }
        }

        let tool_calls: Vec<ToolCall> = tool_blocks
            .into_values()
            .map(|(id, name, buffer)| ToolCall {
                id,
                name,
                arguments: serde_json::from_str(&buffer)
                    .unwrap_or_else(|_| json!({"_raw": buffer})),
            })
            .collect();
        for call in &tool_calls {
            sink(ChatChunk::ToolCall(call.clone()));
        }
        if usage.output_tokens == 0 {
            usage.output_tokens = kaal_core::text::approx_tokens(&content) as u32;
        }
        sink(ChatChunk::Usage(usage.clone()));
        sink(ChatChunk::Done {
            finish_reason: finish_reason.clone(),
        });
        Ok(ChatOutcome {
            content,
            reasoning: (!reasoning.is_empty()).then_some(reasoning),
            tool_calls,
            usage,
            model: request.model,
            provider_id: Some(self.config.id),
            finish_reason,
        })
    }
}

fn encode_message(message: &WireMessage) -> Option<Value> {
    match message.role {
        Role::System => None,
        Role::Tool => Some(json!({
            "role": "user",
            "content": [{
                "type": "tool_result",
                "tool_use_id": message.tool_call_id.clone().unwrap_or_default(),
                "content": message.content,
            }]
        })),
        Role::Assistant => {
            let mut blocks = Vec::new();
            if !message.content.is_empty() {
                blocks.push(json!({"type": "text", "text": message.content}));
            }
            for call in &message.tool_calls {
                blocks.push(json!({
                    "type": "tool_use",
                    "id": call.id,
                    "name": call.name,
                    "input": call.arguments,
                }));
            }
            Some(json!({"role": "assistant", "content": blocks}))
        }
        Role::User => {
            let mut blocks = vec![json!({"type": "text", "text": message.content})];
            for image in &message.images {
                if let Some((mime, data)) = parse_data_url(image) {
                    blocks.push(json!({
                        "type": "image",
                        "source": {"type": "base64", "media_type": mime, "data": data}
                    }));
                }
            }
            Some(json!({"role": "user", "content": blocks}))
        }
    }
}

fn parse_data_url(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    let mime = meta.strip_suffix(";base64")?;
    Some((mime.to_string(), data.to_string()))
}

#[async_trait]
impl ChatProvider for AnthropicProvider {
    fn provider_id(&self) -> ProviderId {
        self.config.id
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::Anthropic
    }

    fn config(&self) -> &ProviderConfig {
        &self.config
    }

    async fn complete(&self, request: ChatRequest) -> Result<ChatOutcome> {
        self.send_once(request).await
    }

    async fn stream(
        &self,
        request: ChatRequest,
        sink: &mut (dyn FnMut(ChatChunk) + Send),
    ) -> Result<ChatOutcome> {
        self.send_streaming(request, sink).await
    }

    async fn discover_models(&self) -> Result<Vec<DiscoveredModel>> {
        let response = self
            .transport
            .execute(self.authorize(HttpRequest::get(format!("{}/models", self.base()))))
            .await?;
        if !response.is_success() {
            return Err(crate::errors::normalize_http_error(
                response.status,
                &response.text(),
            ));
        }
        let value = response.json()?;
        let items = value
            .get("data")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(items
            .into_iter()
            .filter_map(|item| {
                let id = item.get("id").and_then(|v| v.as_str())?.to_string();
                let known = catalog::lookup(&id);
                Some(DiscoveredModel {
                    display_name: item
                        .get("display_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&id)
                        .to_string(),
                    capabilities: known.as_ref().map(|m| m.capabilities).unwrap_or(
                        ModelCapabilities {
                            vision: true,
                            tools: true,
                            streaming: true,
                            json_mode: false,
                            reasoning: true,
                        },
                    ),
                    context_window: known.as_ref().map(|m| m.context_window),
                    model_id: id,
                })
            })
            .collect())
    }

    async fn health(&self) -> Result<ProviderHealth> {
        let started = Instant::now();
        let result = self
            .transport
            .execute(
                self.authorize(HttpRequest::get(format!("{}/models", self.base())))
                    .timeout(std::time::Duration::from_secs(15)),
            )
            .await;
        let latency_ms = started.elapsed().as_millis() as u64;
        Ok(match result {
            Ok(response) => ProviderHealth {
                ok: true,
                latency_ms,
                detail: format!("reachable ({latency_ms} ms)"),
                model_count: response
                    .json()
                    .ok()
                    .and_then(|v| v.get("data").and_then(|d| d.as_array()).map(|a| a.len())),
            },
            Err(error) => ProviderHealth {
                ok: false,
                latency_ms,
                detail: kaal_core::text::redact_secrets(&error.to_string()),
                model_count: None,
            },
        })
    }
}
