//! OpenAI chat-completions dialect. Covers OpenAI, OpenRouter, Groq, NVIDIA NIM,
//! local endpoints and any generic OpenAI-compatible server.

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

pub struct OpenAiProvider {
    transport: Arc<dyn HttpTransport>,
    config: ProviderConfig,
    api_key: Option<SecretString>,
}

impl OpenAiProvider {
    pub fn new(
        transport: Arc<dyn HttpTransport>,
        config: ProviderConfig,
        api_key: Option<SecretString>,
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

    fn chat_url(&self) -> String {
        format!("{}/chat/completions", self.base())
    }

    fn models_url(&self) -> String {
        format!("{}/models", self.base())
    }

    fn authorize(&self, mut request: HttpRequest) -> HttpRequest {
        if let Some(key) = &self.api_key {
            request = request.bearer(key.expose());
        }
        for (name, value) in &self.config.headers {
            request = request.header(name.clone(), value.clone());
        }
        if self.config.kind == ProviderKind::OpenRouter {
            request = request
                .header("HTTP-Referer", "https://github.com/PratoolGit/KAAL")
                .header("X-Title", "KAAL");
        }
        request
    }

    pub fn build_body(&self, request: &ChatRequest, stream: bool) -> Value {
        let mut messages: Vec<Value> = Vec::new();
        if let Some(system) = &request.system {
            messages.push(json!({"role": "system", "content": system}));
        }
        for message in &request.messages {
            messages.push(encode_message(message));
        }
        let mut body = json!({
            "model": request.model,
            "messages": messages,
            "stream": stream,
        });
        if stream {
            body["stream_options"] = json!({"include_usage": true});
        }
        if !request.tools.is_empty() {
            body["tools"] = Value::Array(
                request
                    .tools
                    .iter()
                    .map(|tool| {
                        json!({
                            "type": "function",
                            "function": {
                                "name": tool.name,
                                "description": tool.description,
                                "parameters": tool.input_schema,
                            }
                        })
                    })
                    .collect(),
            );
        }
        if let Some(temperature) = request.temperature {
            body["temperature"] = json!(temperature);
        }
        if let Some(max_tokens) = request.max_tokens {
            body["max_tokens"] = json!(max_tokens);
        }
        if request.json_mode {
            body["response_format"] = json!({"type": "json_object"});
        }
        body
    }

    async fn send_streaming(
        &self,
        request: ChatRequest,
        sink: &mut (dyn FnMut(ChatChunk) + Send),
    ) -> Result<ChatOutcome> {
        let body = self.build_body(&request, true);
        let http = self.authorize(HttpRequest::post_json(self.chat_url(), body));
        let (_, mut stream) = self.transport.execute_stream(http).await?;

        let mut decoder = SseDecoder::new();
        let mut content = String::new();
        let mut reasoning = String::new();
        let mut tool_calls: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
        let mut usage = Usage::default();
        let mut finish_reason = None;

        while let Some(chunk) = stream.next().await {
            let bytes = chunk?;
            for event in decoder.feed(&bytes) {
                if event.data.trim() == "[DONE]" {
                    continue;
                }
                let Ok(value) = serde_json::from_str::<Value>(&event.data) else {
                    continue;
                };
                if let Some(error) = value.get("error") {
                    let message = error
                        .get("message")
                        .and_then(|v| v.as_str())
                        .unwrap_or("provider stream error");
                    return Err(KaalError::Provider(message.to_string()));
                }
                if let Some(u) = value.get("usage").filter(|u| !u.is_null()) {
                    usage.input_tokens =
                        u.get("prompt_tokens").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    usage.output_tokens = u
                        .get("completion_tokens")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as u32;
                }
                let Some(choice) = value.get("choices").and_then(|c| c.get(0)) else {
                    continue;
                };
                if let Some(reason) = choice.get("finish_reason").and_then(|v| v.as_str()) {
                    finish_reason = Some(reason.to_string());
                }
                let delta = choice.get("delta").cloned().unwrap_or(Value::Null);
                if let Some(text) = delta.get("content").and_then(|v| v.as_str()) {
                    if !text.is_empty() {
                        content.push_str(text);
                        sink(ChatChunk::Delta(text.to_string()));
                    }
                }
                let reasoning_text = delta
                    .get("reasoning")
                    .or_else(|| delta.get("reasoning_content"))
                    .and_then(|v| v.as_str());
                if let Some(text) = reasoning_text {
                    if !text.is_empty() {
                        reasoning.push_str(text);
                        sink(ChatChunk::Reasoning(text.to_string()));
                    }
                }
                if let Some(calls) = delta.get("tool_calls").and_then(|v| v.as_array()) {
                    for call in calls {
                        let index =
                            call.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                        let entry = tool_calls.entry(index).or_default();
                        if let Some(id) = call.get("id").and_then(|v| v.as_str()) {
                            if !id.is_empty() {
                                entry.0 = id.to_string();
                            }
                        }
                        if let Some(function) = call.get("function") {
                            if let Some(name) = function.get("name").and_then(|v| v.as_str()) {
                                entry.1.push_str(name);
                            }
                            if let Some(args) = function.get("arguments").and_then(|v| v.as_str()) {
                                entry.2.push_str(args);
                            }
                        }
                    }
                }
            }
        }

        if usage.output_tokens == 0 {
            usage.output_tokens = kaal_core::text::approx_tokens(&content) as u32;
        }
        if usage.input_tokens == 0 {
            usage.input_tokens = request.estimated_prompt_tokens() as u32;
        }

        let calls = tool_calls
            .into_iter()
            .map(|(index, (id, name, args))| {
                let parsed = serde_json::from_str(&args).unwrap_or_else(|_| json!({"_raw": args}));
                ToolCall {
                    id: if id.is_empty() {
                        format!("call_{index}")
                    } else {
                        id
                    },
                    name,
                    arguments: parsed,
                }
            })
            .collect::<Vec<_>>();
        for call in &calls {
            sink(ChatChunk::ToolCall(call.clone()));
        }
        sink(ChatChunk::Usage(usage.clone()));
        sink(ChatChunk::Done {
            finish_reason: finish_reason.clone(),
        });

        Ok(ChatOutcome {
            content,
            reasoning: (!reasoning.is_empty()).then_some(reasoning),
            tool_calls: calls,
            usage,
            model: request.model,
            provider_id: Some(self.config.id),
            finish_reason,
        })
    }

    async fn send_once(&self, request: ChatRequest) -> Result<ChatOutcome> {
        let body = self.build_body(&request, false);
        let http = self.authorize(HttpRequest::post_json(self.chat_url(), body));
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
                .unwrap_or("provider error");
            return Err(KaalError::Provider(message.to_string()));
        }
        let choice = value
            .get("choices")
            .and_then(|c| c.get(0))
            .ok_or_else(|| KaalError::Provider("response contained no choices".into()))?;
        let message = choice.get("message").cloned().unwrap_or(Value::Null);
        let content = message
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let reasoning = message
            .get("reasoning")
            .or_else(|| message.get("reasoning_content"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let tool_calls = message
            .get("tool_calls")
            .and_then(|v| v.as_array())
            .map(|calls| {
                calls
                    .iter()
                    .enumerate()
                    .map(|(index, call)| ToolCall {
                        id: call
                            .get("id")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                            .unwrap_or_else(|| format!("call_{index}")),
                        name: call
                            .pointer("/function/name")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string(),
                        arguments: call
                            .pointer("/function/arguments")
                            .and_then(|v| v.as_str())
                            .and_then(|raw| serde_json::from_str(raw).ok())
                            .unwrap_or_else(|| json!({})),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let usage = Usage {
            input_tokens: value
                .pointer("/usage/prompt_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32,
            output_tokens: value
                .pointer("/usage/completion_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32,
        };
        Ok(ChatOutcome {
            content,
            reasoning,
            tool_calls,
            usage,
            model: request.model,
            provider_id: Some(self.config.id),
            finish_reason: choice
                .get("finish_reason")
                .and_then(|v| v.as_str())
                .map(str::to_string),
        })
    }
}

fn encode_message(message: &WireMessage) -> Value {
    let content = if message.images.is_empty() {
        json!(message.content)
    } else {
        let mut parts = vec![json!({"type": "text", "text": message.content})];
        for image in &message.images {
            parts.push(json!({"type": "image_url", "image_url": {"url": image}}));
        }
        Value::Array(parts)
    };
    let mut value = json!({"role": message.role.as_str(), "content": content});
    if !message.tool_calls.is_empty() {
        value["tool_calls"] = Value::Array(
            message
                .tool_calls
                .iter()
                .map(|call| {
                    json!({
                        "id": call.id,
                        "type": "function",
                        "function": {
                            "name": call.name,
                            "arguments": call.arguments.to_string(),
                        }
                    })
                })
                .collect(),
        );
    }
    if let Some(call_id) = &message.tool_call_id {
        value["tool_call_id"] = json!(call_id);
    }
    value
}

#[async_trait]
impl ChatProvider for OpenAiProvider {
    fn provider_id(&self) -> ProviderId {
        self.config.id
    }

    fn kind(&self) -> ProviderKind {
        self.config.kind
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
            .execute(self.authorize(HttpRequest::get(self.models_url())))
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
                let context_window = item
                    .get("context_length")
                    .or_else(|| item.get("context_window"))
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32);
                let known = catalog::lookup(&id);
                let capabilities =
                    known
                        .as_ref()
                        .map(|m| m.capabilities)
                        .unwrap_or(ModelCapabilities {
                            vision: false,
                            tools: true,
                            streaming: true,
                            json_mode: true,
                            reasoning: false,
                        });
                Some(DiscoveredModel {
                    display_name: item
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&id)
                        .to_string(),
                    model_id: id,
                    context_window,
                    capabilities,
                })
            })
            .collect())
    }

    async fn health(&self) -> Result<ProviderHealth> {
        let started = Instant::now();
        let response = self
            .transport
            .execute(
                self.authorize(HttpRequest::get(self.models_url()))
                    .timeout(std::time::Duration::from_secs(15)),
            )
            .await;
        let latency_ms = started.elapsed().as_millis() as u64;
        match response {
            Ok(response) => {
                let count = response
                    .json()
                    .ok()
                    .and_then(|v| v.get("data").and_then(|d| d.as_array()).map(|a| a.len()));
                Ok(ProviderHealth {
                    ok: true,
                    latency_ms,
                    detail: format!("reachable ({latency_ms} ms)"),
                    model_count: count,
                })
            }
            Err(error) => Ok(ProviderHealth {
                ok: false,
                latency_ms,
                detail: kaal_core::text::redact_secrets(&error.to_string()),
                model_count: None,
            }),
        }
    }
}

pub fn role_from_str(value: &str) -> Role {
    Role::parse(value)
}
