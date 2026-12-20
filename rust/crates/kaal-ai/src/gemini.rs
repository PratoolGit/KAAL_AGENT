//! Google AI Studio / Gemini generateContent API.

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

pub struct GeminiProvider {
    transport: Arc<dyn HttpTransport>,
    config: ProviderConfig,
    api_key: SecretString,
}

impl GeminiProvider {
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

    pub fn build_body(&self, request: &ChatRequest) -> Value {
        let mut contents: Vec<Value> = Vec::new();
        for message in &request.messages {
            if message.role == Role::System {
                continue;
            }
            contents.push(encode_message(message));
        }
        let mut body = json!({"contents": contents});
        if let Some(system) = &request.system {
            body["systemInstruction"] = json!({"parts": [{"text": system}]});
        }
        let mut generation = json!({});
        if let Some(temperature) = request.temperature {
            generation["temperature"] = json!(temperature);
        }
        if let Some(max_tokens) = request.max_tokens {
            generation["maxOutputTokens"] = json!(max_tokens);
        }
        if request.json_mode {
            generation["responseMimeType"] = json!("application/json");
        }
        if !generation.as_object().map(|o| o.is_empty()).unwrap_or(true) {
            body["generationConfig"] = generation;
        }
        if !request.tools.is_empty() {
            body["tools"] = json!([{
                "functionDeclarations": request.tools.iter().map(|tool| json!({
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": sanitize_schema(&tool.input_schema),
                })).collect::<Vec<_>>()
            }]);
        }
        body
    }

    fn url(&self, model: &str, _method: &str, stream: bool) -> String {
        let model = model.strip_prefix("models/").unwrap_or(model);
        let suffix = if stream {
            "streamGenerateContent?alt=sse"
        } else {
            "generateContent"
        };
        let separator = if suffix.contains('?') { "&" } else { "?" };
        format!(
            "{}/models/{}:{}{}key={}",
            self.base(),
            model,
            suffix,
            separator,
            self.api_key.expose()
        )
    }

    fn parse_candidates(value: &Value) -> (String, Vec<ToolCall>, Option<String>, Option<Usage>) {
        let mut text = String::new();
        let mut calls = Vec::new();
        let candidate = value.get("candidates").and_then(|c| c.get(0));
        if let Some(parts) = candidate
            .and_then(|c| c.pointer("/content/parts"))
            .and_then(|p| p.as_array())
        {
            for (index, part) in parts.iter().enumerate() {
                if let Some(chunk) = part.get("text").and_then(|v| v.as_str()) {
                    text.push_str(chunk);
                }
                if let Some(call) = part.get("functionCall") {
                    calls.push(ToolCall {
                        id: format!("call_{index}"),
                        name: call
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string(),
                        arguments: call.get("args").cloned().unwrap_or_else(|| json!({})),
                    });
                }
            }
        }
        let finish = candidate
            .and_then(|c| c.get("finishReason"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let usage = value.get("usageMetadata").map(|u| Usage {
            input_tokens: u
                .get("promptTokenCount")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32,
            output_tokens: u
                .get("candidatesTokenCount")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32,
        });
        (text, calls, finish, usage)
    }

    async fn send_once(&self, request: ChatRequest) -> Result<ChatOutcome> {
        let body = self.build_body(&request);
        let response = self
            .transport
            .execute(HttpRequest::post_json(
                self.url(&request.model, "generateContent", false),
                body,
            ))
            .await?;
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
                .unwrap_or("gemini error");
            return Err(KaalError::Provider(message.to_string()));
        }
        let (content, tool_calls, finish_reason, usage) = Self::parse_candidates(&value);
        Ok(ChatOutcome {
            content,
            reasoning: None,
            tool_calls,
            usage: usage.unwrap_or_default(),
            model: request.model,
            provider_id: Some(self.config.id),
            finish_reason,
        })
    }

    async fn send_streaming(
        &self,
        request: ChatRequest,
        sink: &mut (dyn FnMut(ChatChunk) + Send),
    ) -> Result<ChatOutcome> {
        let body = self.build_body(&request);
        let http = HttpRequest::post_json(
            self.url(&request.model, "streamGenerateContent", true),
            body,
        );
        let (_, mut stream) = self.transport.execute_stream(http).await?;
        let mut decoder = SseDecoder::new();
        let mut content = String::new();
        let mut tool_calls = Vec::new();
        let mut usage = Usage::default();
        let mut finish_reason = None;

        while let Some(chunk) = stream.next().await {
            let bytes = chunk?;
            for event in decoder.feed(&bytes) {
                let Ok(value) = serde_json::from_str::<Value>(&event.data) else {
                    continue;
                };
                if let Some(error) = value.get("error") {
                    let message = error
                        .get("message")
                        .and_then(|v| v.as_str())
                        .unwrap_or("gemini stream error");
                    return Err(KaalError::Provider(message.to_string()));
                }
                let (delta, calls, finish, chunk_usage) = Self::parse_candidates(&value);
                if !delta.is_empty() {
                    content.push_str(&delta);
                    sink(ChatChunk::Delta(delta));
                }
                for call in calls {
                    sink(ChatChunk::ToolCall(call.clone()));
                    tool_calls.push(call);
                }
                if finish.is_some() {
                    finish_reason = finish;
                }
                if let Some(u) = chunk_usage {
                    usage = u;
                }
            }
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
            reasoning: None,
            tool_calls,
            usage,
            model: request.model,
            provider_id: Some(self.config.id),
            finish_reason,
        })
    }
}

/// Gemini rejects JSON-schema keywords it does not support.
fn sanitize_schema(schema: &Value) -> Value {
    match schema {
        Value::Object(map) => {
            let allowed = [
                "type",
                "format",
                "description",
                "nullable",
                "enum",
                "items",
                "properties",
                "required",
                "minimum",
                "maximum",
                "minItems",
                "maxItems",
                "title",
            ];
            let mut out = serde_json::Map::new();
            for (key, value) in map {
                if allowed.contains(&key.as_str()) {
                    out.insert(key.clone(), sanitize_schema(value));
                } else if key == "additionalProperties" {
                    continue;
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(sanitize_schema).collect()),
        other => other.clone(),
    }
}

fn encode_message(message: &WireMessage) -> Value {
    match message.role {
        Role::Tool => json!({
            "role": "user",
            "parts": [{
                "functionResponse": {
                    "name": "tool",
                    "response": {"result": message.content}
                }
            }]
        }),
        Role::Assistant => {
            let mut parts = Vec::new();
            if !message.content.is_empty() {
                parts.push(json!({"text": message.content}));
            }
            for call in &message.tool_calls {
                parts.push(json!({
                    "functionCall": {"name": call.name, "args": call.arguments}
                }));
            }
            json!({"role": "model", "parts": parts})
        }
        _ => {
            let mut parts = vec![json!({"text": message.content})];
            for image in &message.images {
                if let Some((mime, data)) = parse_data_url(image) {
                    parts.push(json!({
                        "inlineData": {"mimeType": mime, "data": data}
                    }));
                }
            }
            json!({"role": "user", "parts": parts})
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
impl ChatProvider for GeminiProvider {
    fn provider_id(&self) -> ProviderId {
        self.config.id
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::Google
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
            .execute(HttpRequest::get(format!(
                "{}/models?key={}",
                self.base(),
                self.api_key.expose()
            )))
            .await?;
        if !response.is_success() {
            return Err(crate::errors::normalize_http_error(
                response.status,
                &response.text(),
            ));
        }
        let value = response.json()?;
        let items = value
            .get("models")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(items
            .into_iter()
            .filter_map(|item| {
                let id = item.get("name").and_then(|v| v.as_str())?.to_string();
                let slug = id.strip_prefix("models/").unwrap_or(&id).to_string();
                let methods = item.get("supportedGenerationMethods");
                let supports_generate = methods
                    .and_then(|m| m.as_array())
                    .map(|m| m.iter().any(|v| v.as_str() == Some("generateContent")))
                    .unwrap_or(true);
                if !supports_generate {
                    return None;
                }
                let known = catalog::lookup(&slug);
                Some(DiscoveredModel {
                    display_name: item
                        .get("displayName")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&slug)
                        .to_string(),
                    context_window: item
                        .get("inputTokenLimit")
                        .and_then(|v| v.as_u64())
                        .map(|v| v as u32)
                        .or_else(|| known.as_ref().map(|m| m.context_window)),
                    capabilities: known.as_ref().map(|m| m.capabilities).unwrap_or(
                        ModelCapabilities {
                            vision: true,
                            tools: true,
                            streaming: true,
                            json_mode: true,
                            reasoning: true,
                        },
                    ),
                    model_id: slug,
                })
            })
            .collect())
    }

    async fn health(&self) -> Result<ProviderHealth> {
        let started = Instant::now();
        let result = self
            .transport
            .execute(
                HttpRequest::get(format!(
                    "{}/models?key={}",
                    self.base(),
                    self.api_key.expose()
                ))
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
                    .and_then(|v| v.get("models").and_then(|m| m.as_array()).map(|a| a.len())),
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
