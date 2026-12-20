//! HTTP surface. Every privileged action is authorized here; the frontend has
//! no direct filesystem, shell or secret access.

use std::convert::Infallible;
use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{
        IntoResponse, Response, Sse,
        sse::{Event, KeepAlive},
    },
    routing::{delete, get, post},
};
use base64::Engine;
use futures_util::stream;
use kaal_agent::{AgentRuntime, ApprovalHandler, SuspendForUser, chat::run_turn};
use kaal_ai::{ChatChunk, catalog};
use kaal_core::{
    AgentMode, AppSettings, AutomationJob, Conversation, KaalError, ProviderConfig, ProviderKind,
    Result, WorkflowStep,
};
use kaal_integrations::Connector;
use kaal_security::{PermissionPolicy, SecretString};
use kaal_voice::providers::{SpeechToText, TextToSpeech};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tower_http::services::{ServeDir, ServeFile};

use crate::state::{
    AppState, BroadcastSink, VERSION, build_connector, parse_provider_id, provider_summary,
    seed_provider_models, snapshot,
};

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

pub struct ApiError(KaalError);

impl From<KaalError> for ApiError {
    fn from(error: KaalError) -> Self {
        Self(error)
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(error: serde_json::Error) -> Self {
        Self(KaalError::InvalidInput(error.to_string()))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = match &self.0 {
            KaalError::InvalidInput(_) => (StatusCode::BAD_REQUEST, "invalid_input"),
            KaalError::Config(_) => (StatusCode::BAD_REQUEST, "not_configured"),
            KaalError::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            KaalError::Auth(_) => (StatusCode::UNAUTHORIZED, "auth"),
            KaalError::PermissionDenied(_) => (StatusCode::FORBIDDEN, "permission_denied"),
            KaalError::RateLimited { .. } => (StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
            KaalError::Network(_) => (StatusCode::BAD_GATEWAY, "network"),
            KaalError::Provider(_) => (StatusCode::BAD_GATEWAY, "provider"),
            KaalError::Tool(_) => (StatusCode::BAD_GATEWAY, "tool"),
            KaalError::Storage(_) => (StatusCode::INTERNAL_SERVER_ERROR, "storage"),
            KaalError::Cancelled => (StatusCode::REQUEST_TIMEOUT, "cancelled"),
            KaalError::ApprovalRequired(_) => (StatusCode::ACCEPTED, "approval_required"),
            KaalError::Timeout(_) => (StatusCode::GATEWAY_TIMEOUT, "timeout"),
            KaalError::Blocked(_) => (StatusCode::FORBIDDEN, "blocked"),
            KaalError::Unsupported(_) => (StatusCode::NOT_IMPLEMENTED, "unsupported"),
            KaalError::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        };
        let message = kaal_core::text::redact_secrets(&self.0.to_string());
        (
            status,
            Json(json!({ "error": { "code": code, "message": message } })),
        )
            .into_response()
    }
}

type ApiResult = std::result::Result<Json<Value>, ApiError>;

// ---------------------------------------------------------------------------
// Router
// ---------------------------------------------------------------------------

pub fn router(state: Arc<AppState>) -> Router {
    router_with_dist(state, web_dist())
}

/// Build the HTTP application using an explicit frontend directory. The
/// desktop bundle resolves this from Tauri's packaged resources, never from
/// the process working directory.
pub fn router_with_dist(state: Arc<AppState>, dist: std::path::PathBuf) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route("/bootstrap", get(bootstrap))
        .route("/providers", get(list_providers).post(add_provider))
        .route("/providers/{id}", delete(delete_provider))
        .route("/providers/{id}/test", post(test_provider))
        .route("/providers/{id}/discover", post(discover_models))
        .route(
            "/conversations",
            get(list_conversations).post(create_conversation),
        )
        .route("/conversations/{id}", delete(delete_conversation))
        .route("/conversations/{id}/messages", get(list_messages))
        .route("/chat", post(chat))
        .route("/memory", get(list_memory).post(add_memory))
        .route("/memory/export", get(export_memory))
        .route("/memory/{id}", delete(delete_memory).patch(update_memory))
        .route("/tasks", get(list_tasks))
        .route("/tasks/{id}", get(task_detail))
        .route("/tools", get(list_tools))
        .route("/agents", get(list_agents))
        .route("/automations", get(list_automations).post(save_automation))
        .route("/automations/{id}", delete(delete_automation))
        .route("/automations/{id}/run", post(run_automation))
        .route("/automations/{id}/runs", get(automation_runs))
        .route("/mcp", get(list_mcp).post(save_mcp))
        .route("/mcp/{id}", delete(delete_mcp))
        .route("/mcp/{id}/start", post(start_mcp))
        .route("/mcp/{id}/stop", post(stop_mcp))
        .route(
            "/integrations",
            get(list_integrations).post(save_integration),
        )
        .route("/integrations/{id}", delete(delete_integration))
        .route("/integrations/{id}/test", post(test_integration))
        .route("/computer/status", get(computer_status))
        .route("/computer/screenshot", post(computer_screenshot))
        .route("/computer/windows", get(computer_windows))
        .route("/voice/transcribe", post(transcribe))
        .route("/voice/synthesize", post(synthesize))
        .route("/voice/status", get(voice_status))
        .route("/live/respond", post(live_respond))
        .route("/live/speak", post(live_speak))
        .route("/sync/status", get(sync_status))
        .route("/sync/now", post(sync_now))
        .route("/activity", get(activity))
        .route("/settings", get(get_settings).patch(patch_settings))
        .route("/permissions", get(list_permissions).post(set_permission))
        .route("/approvals", get(list_approvals))
        .route("/approvals/{id}", post(decide_approval))
        .route("/updates/check", post(check_updates))
        .route("/events", get(events))
        .route_layer(middleware::from_fn_with_state(state.clone(), authorize))
        .with_state(state.clone());

    Router::new().nest("/api", api).fallback_service(
        ServeDir::new(&dist).not_found_service(ServeFile::new(dist.join("index.html"))),
    )
}

fn web_dist() -> std::path::PathBuf {
    std::env::var("KAAL_WEB_DIST")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("apps/web/dist"))
}

/// Loopback token check. The token is generated per launch and handed to the
/// webview through the Tauri bootstrap; nothing else on the machine has it.
async fn authorize(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    request: axum::extract::Request,
    next: Next,
) -> Response {
    if matches!(request.uri().path(), "/health" | "/api/health") {
        return next.run(request).await;
    }
    let provided = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .or_else(|| headers.get("x-kaal-token").and_then(|v| v.to_str().ok()));
    match provided {
        Some(token) if constant_time_eq(token, &state.token) => next.run(request).await,
        _ => (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": {"code": "unauthorized", "message": "missing or invalid session token"}})),
        )
            .into_response(),
    }
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.bytes()
        .zip(b.bytes())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

// ---------------------------------------------------------------------------
// Health and bootstrap
// ---------------------------------------------------------------------------

async fn health() -> Json<Value> {
    Json(json!({"ok": true, "version": VERSION}))
}

async fn bootstrap(State(state): State<Arc<AppState>>) -> ApiResult {
    let settings = state.settings.read().clone();
    let providers = state.db.list_providers().await?;
    let mut provider_rows = Vec::new();
    for provider in &providers {
        let models = state.db.models_for_provider(provider.id).await?;
        provider_rows.push(provider_summary(provider, &models));
    }
    let models = state.db.list_models().await?;
    Ok(Json(json!({
        "snapshot": snapshot(&state).await?,
        "settings": settings,
        "providers": provider_rows,
        "models": models.iter().map(|m| json!({
            "id": m.model_id,
            "displayName": m.display_name,
            "providerId": m.provider_id.as_uuid().to_string(),
            "contextWindow": m.context_window,
            "vision": m.capabilities.vision,
            "tools": m.capabilities.tools,
            "enabled": m.enabled,
        })).collect::<Vec<_>>(),
        "toolCount": state.tools.specs().len(),
        "capabilities": {
            "platform": std::env::consts::OS,
            "computer": cfg!(windows),
            "credentialManager": cfg!(windows),
        }
    })))
}

// ---------------------------------------------------------------------------
// Providers
// ---------------------------------------------------------------------------

async fn list_providers(State(state): State<Arc<AppState>>) -> ApiResult {
    let mut rows = Vec::new();
    for provider in state.db.list_providers().await? {
        let models = state.db.models_for_provider(provider.id).await?;
        rows.push(provider_summary(&provider, &models));
    }
    Ok(Json(
        json!({ "providers": rows, "kinds": ProviderKind::ALL.iter().map(|k| json!({
        "id": k.as_str(),
        "name": k.display_name(),
        "defaultBaseUrl": k.default_base_url(),
        "requiresKey": !matches!(k, ProviderKind::Local),
    })).collect::<Vec<_>>() }),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProviderBody {
    kind: String,
    name: Option<String>,
    api_key: Option<String>,
    base_url: Option<String>,
}

async fn add_provider(
    State(state): State<Arc<AppState>>,
    Json(body): Json<ProviderBody>,
) -> ApiResult {
    let kind = ProviderKind::parse(&body.kind)
        .ok_or_else(|| KaalError::InvalidInput(format!("unknown provider kind `{}`", body.kind)))?;
    let mut provider = ProviderConfig::new(
        kind,
        body.name.unwrap_or_else(|| kind.display_name().into()),
    );
    if let Some(base) = body.base_url.filter(|b| !b.trim().is_empty()) {
        provider.base_url = base.trim_end_matches('/').to_string();
    }
    if let Some(key) = body.api_key.filter(|k| !k.trim().is_empty()) {
        let credential_key = provider
            .credential_key
            .clone()
            .unwrap_or_else(|| format!("provider:{}", provider.id.as_uuid()));
        state.vault.set(&credential_key, key.trim())?;
        provider.credential_key = Some(credential_key);
    }
    if kind != ProviderKind::Local && provider.credential_key.is_none() {
        return Err(KaalError::Config("an API key is required for this provider".into()).into());
    }
    state.db.upsert_provider(&provider).await?;
    let seeded = seed_provider_models(&state.db, &provider).await?;
    let models = state.db.models_for_provider(provider.id).await?;
    Ok(Json(json!({
        "provider": provider_summary(&provider, &models),
        "seededModels": seeded
    })))
}

async fn delete_provider(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    let id = parse_provider_id(&id)?;
    if let Some(provider) = state.db.get_provider(id).await? {
        if let Some(key) = provider.credential_key {
            let _ = state.vault.delete(&key);
        }
    }
    state.db.delete_provider(id).await?;
    Ok(Json(json!({ "deleted": true })))
}

async fn test_provider(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    let id = parse_provider_id(&id)?;
    let provider = state
        .db
        .get_provider(id)
        .await?
        .ok_or_else(|| KaalError::NotFound("provider".into()))?;
    let client = state.provider(&provider)?;
    let health = client.health().await?;
    Ok(Json(json!({
        "ok": health.ok,
        "latencyMs": health.latency_ms,
        "detail": health.detail,
        "modelCount": health.model_count
    })))
}

async fn discover_models(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    let id = parse_provider_id(&id)?;
    let provider = state
        .db
        .get_provider(id)
        .await?
        .ok_or_else(|| KaalError::NotFound("provider".into()))?;
    let client = state.provider(&provider)?;
    let discovered = client.discover_models().await?;
    let mut added = 0;
    for model in &discovered {
        let template = catalog::lookup(&model.model_id);
        let info = kaal_core::ModelInfo {
            provider_id: provider.id,
            model_id: model.model_id.clone(),
            display_name: model.display_name.clone(),
            context_window: model
                .context_window
                .or(template.map(|t| t.context_window))
                .unwrap_or(8_192),
            max_output_tokens: template.map(|t| t.max_output).unwrap_or(4_096),
            input_cost_per_mtok: template.map(|t| t.input_cost).unwrap_or(0.0),
            output_cost_per_mtok: template.map(|t| t.output_cost).unwrap_or(0.0),
            capabilities: if model.capabilities == Default::default() {
                template.map(|t| t.capabilities).unwrap_or_default()
            } else {
                model.capabilities
            },
            latency_class: template
                .map(|t| t.latency)
                .unwrap_or(kaal_core::LatencyClass::Balanced),
            coding_score: template.map(|t| t.coding).unwrap_or(50),
            reasoning_score: template.map(|t| t.reasoning).unwrap_or(50),
            source: kaal_core::ModelSource::Discovered,
            enabled: true,
            last_seen_at: Some(chrono::Utc::now()),
        };
        state.db.upsert_model(&info).await?;
        added += 1;
    }
    Ok(Json(json!({ "discovered": added })))
}

// ---------------------------------------------------------------------------
// Conversations
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct PageQuery {
    limit: Option<i64>,
    #[serde(default)]
    query: Option<String>,
}

async fn list_conversations(
    State(state): State<Arc<AppState>>,
    Query(q): Query<PageQuery>,
) -> ApiResult {
    let conversations = state
        .db
        .list_conversations(false, q.limit.unwrap_or(50))
        .await?;
    Ok(Json(json!({ "conversations": conversations })))
}

async fn create_conversation(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> ApiResult {
    let title = body
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("New conversation");
    let mut conversation = Conversation::new(title);
    conversation.model = body
        .get("model")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    state.db.create_conversation(&conversation).await?;
    Ok(Json(json!({ "conversation": conversation })))
}

async fn delete_conversation(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult {
    let id: kaal_core::ConversationId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid conversation id".into()))?;
    state.db.delete_conversation(id).await?;
    Ok(Json(json!({ "deleted": true })))
}

async fn list_messages(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    let id: kaal_core::ConversationId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid conversation id".into()))?;
    let messages = state.db.list_messages(id, 500).await?;
    Ok(Json(json!({ "messages": messages })))
}

// ---------------------------------------------------------------------------
// Chat (SSE)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChatBody {
    conversation_id: Option<String>,
    text: String,
    model: Option<String>,
    mode: Option<String>,
    /// Optional specialized agent role; scopes the tools the model can call.
    agent: Option<String>,
}

async fn chat(
    State(state): State<Arc<AppState>>,
    Json(body): Json<ChatBody>,
) -> std::result::Result<
    Sse<impl futures_util::Stream<Item = std::result::Result<Event, Infallible>>>,
    ApiError,
> {
    if body.text.trim().is_empty() {
        return Err(KaalError::InvalidInput("message is empty".into()).into());
    }
    let resolved = state.resolve_model(body.model.as_deref()).await?;
    let provider = state.provider(&resolved.provider)?;
    let conversation_id = match body.conversation_id.as_deref() {
        Some(id) => id
            .parse::<kaal_core::ConversationId>()
            .map_err(|_| KaalError::InvalidInput("invalid conversation id".into()))?,
        None => {
            let title: String = body.text.chars().take(48).collect();
            let conversation = Conversation::new(title);
            state.db.create_conversation(&conversation).await?;
            conversation.id
        }
    };
    let mode = AgentMode::parse(body.mode.as_deref().unwrap_or("ask"));

    let (tx, rx) = mpsc::unbounded_channel::<Value>();
    let state_clone = state.clone();
    let model_id = resolved.model_id.clone();
    let provider_label = resolved.provider.kind.as_str().to_string();
    let reason = resolved.reason.clone();
    let text = body.text.clone();
    let settings = state.settings.read().clone();

    tokio::spawn(async move {
        let _ = tx.send(json!({
            "type": "meta",
            "conversationId": conversation_id.as_uuid().to_string(),
            "model": model_id,
            "provider": provider_label,
            "reason": reason,
            "mode": mode.as_str(),
            "agent": body.agent.clone(),
        }));
        if mode == AgentMode::Ask {
            let sink_tx = tx.clone();
            let mut sink = move |chunk: ChatChunk| match chunk {
                ChatChunk::Delta(text) => {
                    let _ = sink_tx.send(json!({"type": "delta", "text": text}));
                }
                ChatChunk::Reasoning(text) => {
                    let _ = sink_tx.send(json!({"type": "reasoning", "text": text}));
                }
                ChatChunk::ToolCall(call) => {
                    let _ = sink_tx.send(json!({"type": "tool_call", "name": call.name, "arguments": call.arguments}));
                }
                ChatChunk::Usage(usage) => {
                    let _ = sink_tx.send(json!({"type": "usage", "input": usage.input_tokens, "output": usage.output_tokens}));
                }
                ChatChunk::Done { .. } => {}
            };
            match run_turn(
                provider.as_ref(),
                &model_id,
                &state_clone.db,
                &state_clone.memory,
                &BroadcastSink {
                    sender: state_clone.events.clone(),
                },
                conversation_id,
                &text,
                &mut sink,
                settings.max_context_tokens.min(4_000) as usize,
            )
            .await
            {
                Ok(outcome) => {
                    let _ = tx.send(json!({
                        "type": "done",
                        "content": outcome.content,
                        "model": model_id,
                        "tokensIn": outcome.usage.input_tokens,
                        "tokensOut": outcome.usage.output_tokens,
                    }));
                }
                Err(error) => {
                    let _ = tx.send(json!({
                        "type": "error",
                        "message": kaal_core::text::redact_secrets(&error.to_string())
                    }));
                }
            }
        } else {
            let events = BroadcastSink {
                sender: state_clone.events.clone(),
            };
            let role = match body.agent.as_deref() {
                Some(id) if !id.is_empty() && id != "assistant" => {
                    match kaal_agent::roles::role(id) {
                        Some(role) => Some(role),
                        None => {
                            let _ = tx.send(json!({
                                "type": "error",
                                "message": format!("unknown agent role `{id}`"),
                            }));
                            return;
                        }
                    }
                }
                _ => None,
            };
            let scoped = match kaal_agent::scope_registry(&state_clone.tools, role.map(|r| r.id)) {
                Ok(scoped) => scoped,
                Err(error) => {
                    let _ = tx.send(json!({"type": "error", "message": error.to_string()}));
                    return;
                }
            };
            let mut agent_config = state_clone.agent_config();
            if let Some(role) = role {
                agent_config.max_steps = role.max_steps;
            }
            let runtime = AgentRuntime::new(
                provider,
                &model_id,
                scoped,
                state_clone.tool_ctx.clone(),
                state_clone.policy.clone(),
                state_clone.audit.clone(),
                state_clone.db.clone(),
                state_clone.memory.clone(),
                Arc::new(events),
                agent_config,
            );
            let approvals: Box<dyn ApprovalHandler> = if settings.autonomy_level >= 3 {
                Box::new(kaal_agent::AutoApprove)
            } else {
                Box::new(SuspendForUser)
            };
            match runtime
                .run(
                    &text,
                    mode,
                    Some(conversation_id),
                    approvals.as_ref(),
                    CancellationToken::new(),
                )
                .await
            {
                Ok(outcome) => {
                    let task = outcome.task();
                    let payload = match &outcome {
                        kaal_agent::RunOutcome::Completed {
                            answer,
                            verification,
                            ..
                        } => json!({
                            "type": "done",
                            "content": answer,
                            "verification": verification,
                            "taskId": task.id.as_uuid().to_string(),
                            "status": task.status.as_str(),
                            "model": model_id,
                        }),
                        kaal_agent::RunOutcome::Plan { plan, .. } => json!({
                            "type": "done",
                            "content": plan,
                            "taskId": task.id.as_uuid().to_string(),
                            "status": "planned",
                            "model": model_id,
                        }),
                        kaal_agent::RunOutcome::AwaitingApproval { approval, .. } => json!({
                            "type": "approval",
                            "taskId": task.id.as_uuid().to_string(),
                            "approval": approval,
                        }),
                        kaal_agent::RunOutcome::Cancelled { .. } => json!({
                            "type": "error",
                            "message": "run cancelled",
                        }),
                        kaal_agent::RunOutcome::Failed { error, .. } => json!({
                            "type": "error",
                            "message": error,
                        }),
                    };
                    let _ = tx.send(payload);
                }
                Err(error) => {
                    let _ = tx.send(json!({
                        "type": "error",
                        "message": kaal_core::text::redact_secrets(&error.to_string())
                    }));
                }
            }
        }
    });

    let stream = stream::unfold(rx, |mut rx| async move {
        match rx.recv().await {
            Some(value) => {
                let event = Event::default()
                    .json_data(&value)
                    .unwrap_or_else(|_| Event::default());
                Some((Ok(event), rx))
            }
            None => None,
        }
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

// ---------------------------------------------------------------------------
// Memory
// ---------------------------------------------------------------------------

async fn list_memory(State(state): State<Arc<AppState>>, Query(q): Query<PageQuery>) -> ApiResult {
    let items = match q.query.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(query) => {
            state
                .db
                .search_memory(query, q.limit.unwrap_or(100))
                .await?
        }
        None => state.db.list_memories(None, q.limit.unwrap_or(100)).await?,
    };
    let counts = state.db.memory_counts().await?;
    Ok(Json(json!({
        "memories": items,
        "counts": counts.iter().map(|(kind, count)| json!({
            "kind": kind.as_str(),
            "count": count
        })).collect::<Vec<_>>()
    })))
}

async fn add_memory(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> ApiResult {
    let content = body
        .get("content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KaalError::InvalidInput("content is required".into()))?;
    let kind = kaal_core::MemoryKind::parse(
        body.get("kind")
            .and_then(|v| v.as_str())
            .unwrap_or("semantic"),
    )
    .unwrap_or(kaal_core::MemoryKind::Semantic);
    let tags = body
        .get("tags")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|t| t.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let importance = body
        .get("importance")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.6) as f32;
    let item = state
        .memory
        .remember(kind, content, tags, importance, None)
        .await?;
    Ok(Json(json!({ "memory": item })))
}

async fn update_memory(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult {
    let id: kaal_core::MemoryId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid memory id".into()))?;
    let mut item = state
        .db
        .get_memory(id)
        .await?
        .ok_or_else(|| KaalError::NotFound("memory".into()))?;
    if let Some(content) = body.get("content").and_then(|v| v.as_str()) {
        item.content = content.to_string();
        item.content_hash = kaal_core::text::content_hash(content);
    }
    if let Some(importance) = body.get("importance").and_then(|v| v.as_f64()) {
        item.importance = (importance as f32).clamp(0.0, 1.0);
    }
    if let Some(kind) = body.get("kind").and_then(|v| v.as_str()) {
        item.kind = kaal_core::MemoryKind::parse(kind).unwrap_or(item.kind);
    }
    item.updated_at = chrono::Utc::now();
    state.db.update_memory(&item).await?;
    Ok(Json(json!({ "memory": item })))
}

async fn delete_memory(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    let id: kaal_core::MemoryId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid memory id".into()))?;
    state.db.delete_memory(id).await?;
    Ok(Json(json!({ "deleted": true })))
}

async fn export_memory(State(state): State<Arc<AppState>>) -> ApiResult {
    let memories = state.db.export_memories().await?;
    Ok(Json(
        json!({ "exportedAt": chrono::Utc::now(), "memories": memories }),
    ))
}

// ---------------------------------------------------------------------------
// Tasks and tools
// ---------------------------------------------------------------------------

async fn list_tasks(State(state): State<Arc<AppState>>, Query(q): Query<PageQuery>) -> ApiResult {
    let tasks = state.db.list_tasks(None, q.limit.unwrap_or(50)).await?;
    Ok(Json(json!({ "tasks": tasks })))
}

async fn task_detail(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    let id: kaal_core::TaskId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid task id".into()))?;
    let task = state
        .db
        .get_task(id)
        .await?
        .ok_or_else(|| KaalError::NotFound("task".into()))?;
    let steps = state.db.list_steps(id).await?;
    Ok(Json(json!({ "task": task, "steps": steps })))
}

async fn list_tools(State(state): State<Arc<AppState>>) -> ApiResult {
    let tools = state.tools.specs();
    Ok(Json(json!({
        "tools": tools.iter().map(|spec| json!({
            "name": spec.name,
            "description": spec.description,
            "category": spec.category.as_str(),
            "risk": spec.risk.as_str(),
            "requiresApproval": spec.requires_approval,
            "source": serde_json::to_value(spec.source).unwrap_or_default(),
        })).collect::<Vec<_>>()
    })))
}

async fn list_agents(State(state): State<Arc<AppState>>) -> ApiResult {
    let agents = kaal_agent::ROLES
        .iter()
        .map(|role| {
            json!({
                "id": role.id,
                "name": role.name,
                "tagline": role.tagline,
                "description": role.description,
                "tools": role.available_tools(&state.tools),
                "categories": role.category_names(),
                "maxSteps": role.max_steps,
                "writes": role.writes,
            })
        })
        .collect::<Vec<_>>();
    Ok(Json(json!({ "agents": agents })))
}

// ---------------------------------------------------------------------------
// Automations
// ---------------------------------------------------------------------------

async fn list_automations(State(state): State<Arc<AppState>>) -> ApiResult {
    let jobs = state.db.list_automations().await?;
    Ok(Json(json!({ "automations": jobs })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AutomationBody {
    name: String,
    #[serde(default)]
    description: Option<String>,
    trigger: Value,
    steps: Vec<WorkflowStep>,
    #[serde(default = "default_true")]
    enabled: bool,
}

fn default_true() -> bool {
    true
}

async fn save_automation(
    State(state): State<Arc<AppState>>,
    Json(body): Json<AutomationBody>,
) -> ApiResult {
    let trigger = parse_trigger(&body.trigger)?;
    let now = chrono::Utc::now();
    let job = AutomationJob {
        id: kaal_core::AutomationId::new(),
        name: body.name,
        description: body.description,
        next_run_at: kaal_automation::next_run_for(&trigger, now),
        trigger,
        steps: body.steps,
        enabled: body.enabled,
        last_run_at: None,
        last_status: None,
        created_at: now,
        updated_at: now,
    };
    kaal_automation::validate_job(&job)?;
    state.db.upsert_automation(&job).await?;
    Ok(Json(json!({ "automation": job })))
}

fn parse_trigger(value: &Value) -> Result<kaal_core::AutomationTrigger> {
    let kind = value
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("manual");
    Ok(match kind {
        "schedule" | "cron" => {
            let cron = value
                .get("cron")
                .and_then(|v| v.as_str())
                .ok_or_else(|| KaalError::InvalidInput("cron expression is required".into()))?;
            kaal_automation::CronSchedule::parse(cron)?;
            kaal_core::AutomationTrigger::Schedule {
                cron: cron.to_string(),
                timezone: value
                    .get("timezone")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
            }
        }
        "event" => kaal_core::AutomationTrigger::Event {
            source: value
                .get("source")
                .and_then(|v| v.as_str())
                .ok_or_else(|| KaalError::InvalidInput("event source is required".into()))?
                .to_string(),
            key: value
                .get("key")
                .and_then(|v| v.as_str())
                .ok_or_else(|| KaalError::InvalidInput("event key is required".into()))?
                .to_string(),
        },
        _ => kaal_core::AutomationTrigger::Manual,
    })
}

async fn delete_automation(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult {
    let id: kaal_core::AutomationId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid automation id".into()))?;
    state.db.delete_automation(id).await?;
    Ok(Json(json!({ "deleted": true })))
}

async fn run_automation(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    let id: kaal_core::AutomationId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid automation id".into()))?;
    let mut job = state
        .db
        .get_automation(id)
        .await?
        .ok_or_else(|| KaalError::NotFound("automation".into()))?;
    let report = state
        .automation
        .run_and_persist(&mut job, &kaal_automation::CancelToken::new())
        .await?;
    Ok(Json(json!({
        "run": report.run,
        "steps": report.steps.iter().map(|s| json!({
            "id": s.step_id,
            "title": s.title,
            "success": s.success,
            "skipped": s.skipped,
            "attempts": s.attempts,
            "output": s.output,
            "error": s.error,
        })).collect::<Vec<_>>()
    })))
}

async fn automation_runs(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    let id: kaal_core::AutomationId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid automation id".into()))?;
    let runs = state.db.automation_runs(Some(id), 25).await?;
    Ok(Json(json!({ "runs": runs })))
}

// ---------------------------------------------------------------------------
// MCP
// ---------------------------------------------------------------------------

async fn list_mcp(State(state): State<Arc<AppState>>) -> ApiResult {
    let servers = state.db.list_mcp_servers().await?;
    let running = state.mcp.read();
    Ok(Json(json!({
        "servers": servers.iter().map(|server| json!({
            "id": server.id.as_uuid().to_string(),
            "name": server.name,
            "transport": match server.transport { kaal_core::McpTransport::Stdio => "stdio", _ => "http" },
            "command": server.command,
            "args": server.args,
            "url": server.url,
            "enabled": server.enabled,
            "trusted": server.trusted,
            "running": running.contains_key(&server.id.as_uuid().to_string()),
        })).collect::<Vec<_>>(),
        "tools": state.tools.specs().iter().filter(|t| t.category == kaal_core::ToolCategory::Mcp).map(|t| json!({
            "name": t.name,
            "description": t.description,
        })).collect::<Vec<_>>()
    })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct McpBody {
    name: String,
    transport: String,
    #[serde(default)]
    command: Option<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default = "default_true")]
    trusted: bool,
}

async fn save_mcp(State(state): State<Arc<AppState>>, Json(body): Json<McpBody>) -> ApiResult {
    let transport = match body.transport.as_str() {
        "stdio" => kaal_core::McpTransport::Stdio,
        "http" => kaal_core::McpTransport::Http,
        other => {
            return Err(KaalError::InvalidInput(format!("unknown transport `{other}`")).into());
        }
    };
    if transport == kaal_core::McpTransport::Stdio && body.command.is_none() {
        return Err(KaalError::InvalidInput("stdio servers need a command".into()).into());
    }
    if transport == kaal_core::McpTransport::Http && body.url.is_none() {
        return Err(KaalError::InvalidInput("HTTP servers need a url".into()).into());
    }
    let now = chrono::Utc::now();
    let server = kaal_core::McpServerConfig {
        id: kaal_core::McpServerId::new(),
        name: body.name,
        transport,
        command: body.command,
        args: body.args,
        url: body.url,
        credential_key: None,
        env: Default::default(),
        enabled: true,
        trusted: body.trusted,
        created_at: now,
        updated_at: now,
    };
    state.db.upsert_mcp_server(&server).await?;
    let tools = match state.start_mcp_server(&server).await {
        Ok(count) => count,
        Err(error) => {
            state.db.set_mcp_enabled(server.id, false).await?;
            return Err(error.into());
        }
    };
    Ok(Json(json!({
        "server": server,
        "tools": tools
    })))
}

async fn delete_mcp(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    state.stop_mcp_server(&id).await;
    let id: kaal_core::McpServerId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid server id".into()))?;
    state.db.delete_mcp_server(id).await?;
    Ok(Json(json!({ "deleted": true })))
}

async fn start_mcp(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    let id: kaal_core::McpServerId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid server id".into()))?;
    let server = state
        .db
        .get_mcp_server(id)
        .await?
        .ok_or_else(|| KaalError::NotFound("mcp server".into()))?;
    let tools = state.start_mcp_server(&server).await?;
    state.db.set_mcp_enabled(id, true).await?;
    Ok(Json(json!({ "tools": tools })))
}

async fn stop_mcp(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    state.stop_mcp_server(&id).await;
    if let Ok(parsed) = id.parse::<kaal_core::McpServerId>() {
        state.db.set_mcp_enabled(parsed, false).await?;
    }
    Ok(Json(json!({ "stopped": true })))
}

// ---------------------------------------------------------------------------
// Integrations
// ---------------------------------------------------------------------------

async fn list_integrations(State(state): State<Arc<AppState>>) -> ApiResult {
    let configured = state.db.list_integrations().await?;
    Ok(Json(json!({
        "catalog": kaal_integrations::catalog().iter().map(|entry| json!({
            "kind": entry.kind.as_str(),
            "name": entry.name,
            "description": entry.description,
            "auth": entry.auth,
            "settings": entry.settings,
        })).collect::<Vec<_>>(),
        "configured": configured.iter().map(|config| json!({
            "id": config.id.as_uuid().to_string(),
            "kind": config.kind.as_str(),
            "name": config.display_name,
            "enabled": config.enabled,
            "connected": config.connected,
            "settings": config.settings,
            "lastError": config.last_error,
            "lastCheckedAt": config.last_checked_at,
        })).collect::<Vec<_>>(),
    })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IntegrationBody {
    kind: String,
    name: Option<String>,
    #[serde(default)]
    settings: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    secret: Option<String>,
}

async fn save_integration(
    State(state): State<Arc<AppState>>,
    Json(body): Json<IntegrationBody>,
) -> ApiResult {
    let kind = kaal_core::IntegrationKind::parse(&body.kind)
        .ok_or_else(|| KaalError::InvalidInput(format!("unknown integration `{}`", body.kind)))?;
    let now = chrono::Utc::now();
    let mut config = kaal_core::IntegrationConfig {
        id: kaal_core::IntegrationId::new(),
        kind,
        display_name: body.name.unwrap_or_else(|| kind.display_name().to_string()),
        settings: body.settings,
        credential_key: None,
        enabled: true,
        connected: false,
        last_checked_at: None,
        last_error: None,
        created_at: now,
        updated_at: now,
    };
    if let Some(secret) = body.secret.filter(|s| !s.trim().is_empty()) {
        let key = format!("integration:{}", config.id.as_uuid());
        state.vault.set(&key, secret.trim())?;
        config.credential_key = Some(key);
    }
    let connector = build_connector(&config, state.vault.clone(), state.http.clone())?;
    match connector.test().await {
        Ok(detail) => {
            config.connected = true;
            config.last_error = None;
            state.db.upsert_integration(&config).await?;
            for tool in kaal_integrations::integration_tools(&[connector]) {
                state.tools.register(tool);
            }
            Ok(Json(json!({ "integration": config, "detail": detail })))
        }
        Err(error) => {
            config.last_error = Some(error.to_string());
            state.db.upsert_integration(&config).await?;
            Err(error.into())
        }
    }
}

async fn test_integration(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    let id: kaal_core::IntegrationId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid integration id".into()))?;
    let config = state
        .db
        .get_integration(id)
        .await?
        .ok_or_else(|| KaalError::NotFound("integration".into()))?;
    let connector = build_connector(&config, state.vault.clone(), state.http.clone())?;
    let detail = connector.test().await?;
    state.db.set_integration_status(id, true, None).await?;
    Ok(Json(json!({ "ok": true, "detail": detail })))
}

async fn delete_integration(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult {
    let id: kaal_core::IntegrationId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid integration id".into()))?;
    state.db.delete_integration(id).await?;
    Ok(Json(json!({ "deleted": true })))
}

// ---------------------------------------------------------------------------
// Computer
// ---------------------------------------------------------------------------

async fn computer_status(State(state): State<Arc<AppState>>) -> ApiResult {
    Ok(Json(json!({
        "platform": std::env::consts::OS,
        "available": cfg!(windows),
        "backend": if cfg!(windows) { "Windows UI Automation" } else { "unavailable on this platform" },
        "tools": state.tools.specs().iter().filter(|t| t.category == kaal_core::ToolCategory::Computer).map(|t| json!({
            "name": t.name,
            "risk": t.risk.as_str(),
            "requiresApproval": t.requires_approval,
        })).collect::<Vec<_>>()
    })))
}

async fn computer_screenshot(State(state): State<Arc<AppState>>) -> ApiResult {
    let shot = state.computer.screenshot().await?;
    Ok(Json(json!({
        "width": shot.width,
        "height": shot.height,
        "dataUrl": shot.data_url(),
        "capturedAt": chrono::Utc::now()
    })))
}

async fn computer_windows(State(state): State<Arc<AppState>>) -> ApiResult {
    let windows = state.computer.windows().await?;
    Ok(Json(json!({ "windows": windows })))
}

// ---------------------------------------------------------------------------
// Voice
// ---------------------------------------------------------------------------

async fn voice_status(State(state): State<Arc<AppState>>) -> ApiResult {
    let providers = state.db.list_providers().await?;
    let openai = providers.iter().find(|p| p.kind == ProviderKind::OpenAi);
    Ok(Json(json!({
        "stt": openai.is_some(),
        "tts": openai.is_some(),
        "provider": openai.map(|p| p.name.clone()),
        "note": if openai.is_some() {
            "Speech uses your OpenAI provider (Whisper + TTS)."
        } else {
            "Add an OpenAI provider to enable speech recognition and synthesis."
        },
        "wakeWord": state.settings.read().voice.wake_word,
        "handsFree": state.settings.read().voice.hands_free,
    })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TranscribeBody {
    audio_base64: String,
    #[serde(default)]
    mime: Option<String>,
}

async fn transcribe(
    State(state): State<Arc<AppState>>,
    Json(body): Json<TranscribeBody>,
) -> ApiResult {
    let providers = state.db.list_providers().await?;
    let provider = providers
        .iter()
        .find(|p| p.kind == ProviderKind::OpenAi)
        .ok_or_else(|| {
            KaalError::Config("speech needs an OpenAI provider (Settings → Providers)".into())
        })?;
    let key = provider
        .credential_key
        .as_deref()
        .and_then(|key| state.vault.get(key).ok().flatten())
        .ok_or_else(|| KaalError::Auth("OpenAI API key is missing".into()))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(body.audio_base64)
        .map_err(|_| KaalError::InvalidInput("audio is not valid base64".into()))?;
    let stt = kaal_voice::providers::OpenAiWhisper::new(
        state.http.clone(),
        "https://api.openai.com/v1",
        key,
        "whisper-1",
    );
    let transcript = stt
        .transcribe(kaal_voice::providers::AudioInput {
            bytes,
            mime: body.mime.unwrap_or_else(|| "audio/webm".into()),
            sample_rate: 48_000,
        })
        .await?;
    Ok(Json(
        json!({ "text": transcript.text, "confidence": transcript.confidence }),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SynthesizeBody {
    text: String,
    #[serde(default)]
    voice: Option<String>,
    #[serde(default)]
    rate: Option<f32>,
}

async fn synthesize(
    State(state): State<Arc<AppState>>,
    Json(body): Json<SynthesizeBody>,
) -> ApiResult {
    let providers = state.db.list_providers().await?;
    let provider = providers
        .iter()
        .find(|p| p.kind == ProviderKind::OpenAi)
        .ok_or_else(|| {
            KaalError::Config("speech needs an OpenAI provider (Settings → Providers)".into())
        })?;
    let key = provider
        .credential_key
        .as_deref()
        .and_then(|key| state.vault.get(key).ok().flatten())
        .ok_or_else(|| KaalError::Auth("OpenAI API key is missing".into()))?;
    let tts = kaal_voice::providers::OpenAiTts::new(
        state.http.clone(),
        "https://api.openai.com/v1",
        key,
        "gpt-4o-mini-tts",
    );
    let clip = tts
        .synthesize(&body.text, body.voice.as_deref(), body.rate.unwrap_or(1.0))
        .await?;
    Ok(Json(json!({
        "mime": clip.mime,
        "audioBase64": base64::engine::general_purpose::STANDARD.encode(&clip.bytes)
    })))
}

#[derive(Deserialize)]
struct LiveBody {
    text: String,
}

async fn live_respond(State(state): State<Arc<AppState>>, Json(body): Json<LiveBody>) -> ApiResult {
    let responder = crate::state::ChatResponder {
        state: state.clone(),
    };
    let answer = kaal_realtime::Responder::respond(&responder, &body.text).await?;
    Ok(Json(json!({ "answer": answer })))
}

#[derive(Deserialize)]
struct SpeakBody {
    text: String,
    #[serde(default)]
    voice: Option<String>,
}

/// Speak through the Live Talk engine so barge-in and playback state are real.
async fn live_speak(State(state): State<Arc<AppState>>, Json(body): Json<SpeakBody>) -> ApiResult {
    let providers = state.db.list_providers().await?;
    let provider = providers
        .iter()
        .find(|p| p.kind == ProviderKind::OpenAi)
        .ok_or_else(|| {
            KaalError::Config("speech needs an OpenAI provider (Settings → Providers)".into())
        })?;
    let key = provider
        .credential_key
        .as_deref()
        .and_then(|key| state.vault.get(key).ok().flatten())
        .ok_or_else(|| KaalError::Auth("OpenAI API key is missing".into()))?;
    let tts = kaal_voice::providers::OpenAiTts::new(
        state.http.clone(),
        "https://api.openai.com/v1",
        key.clone(),
        "gpt-4o-mini-tts",
    );
    let stt = kaal_voice::providers::OpenAiWhisper::new(
        state.http.clone(),
        "https://api.openai.com/v1",
        key,
        "whisper-1",
    );
    let responder = crate::state::ChatResponder {
        state: state.clone(),
    };
    let talk =
        kaal_realtime::LiveTalk::new(Arc::new(stt), Arc::new(tts), Arc::new(responder), 16_000)
            .with_voice(body.voice.clone(), state.settings.read().voice.speech_rate);
    let mut events = talk.subscribe();
    let clip = talk.speak(&body.text).await?;
    let mut emitted = Vec::new();
    while let Ok(event) = events.try_recv() {
        emitted.push(serde_json::to_value(&event).unwrap_or(Value::Null));
    }
    talk.playback_finished();
    Ok(Json(json!({
        "mime": clip.mime,
        "audioBase64": base64::engine::general_purpose::STANDARD.encode(&clip.bytes),
        "events": emitted,
    })))
}

async fn sync_status(State(state): State<Arc<AppState>>) -> ApiResult {
    Ok(Json(json!({
        "enabled": state.settings.read().sync_enabled,
        "queued": state.sync.queued(),
        "device": crate::state::hostname(),
        "folder": state.data_dir.join("sync").display().to_string(),
    })))
}

async fn sync_now(State(state): State<Arc<AppState>>) -> ApiResult {
    let push = state.sync.flush(100).await;
    let pull = state.sync.pull_and_apply().await;
    Ok(Json(
        json!({ "push": push, "pull": pull, "queued": state.sync.queued() }),
    ))
}

// ---------------------------------------------------------------------------
// Activity, settings, permissions, approvals, updates
// ---------------------------------------------------------------------------

async fn activity(State(state): State<Arc<AppState>>, Query(q): Query<PageQuery>) -> ApiResult {
    let limit = q.limit.unwrap_or(100);
    let logs = state.db.execution_logs(limit).await?;
    let audit = state.audit.recent(limit as usize).await?;
    Ok(Json(json!({ "executions": logs, "audit": audit })))
}

async fn get_settings(State(state): State<Arc<AppState>>) -> ApiResult {
    let settings = state.settings.read().clone();
    Ok(Json(json!({ "settings": settings })))
}

async fn patch_settings(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> ApiResult {
    let settings = state.settings.read().clone();
    let merged: AppSettings = merge_settings(&settings, &body)?;
    if merged.launch_at_startup != settings.launch_at_startup {
        crate::startup::apply(merged.launch_at_startup)?;
    }
    let settings = merged;
    state.db.save_settings(&settings).await?;
    *state.settings.write() = settings.clone();
    *state.policy.write() = PermissionPolicy::default_for(settings.autonomy_level);
    Ok(Json(json!({ "settings": settings })))
}

fn merge_settings(current: &AppSettings, patch: &Value) -> Result<AppSettings> {
    let mut base = serde_json::to_value(current)
        .map_err(|e| KaalError::Internal(format!("settings serialization failed: {e}")))?;
    merge_json(&mut base, patch);
    serde_json::from_value(base)
        .map_err(|e| KaalError::InvalidInput(format!("invalid settings: {e}")))
}

fn merge_json(base: &mut Value, patch: &Value) {
    match (base, patch) {
        (Value::Object(base), Value::Object(patch)) => {
            for (key, value) in patch {
                match base.get_mut(key) {
                    Some(existing) => merge_json(existing, value),
                    None => {
                        base.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        (base, patch) => *base = patch.clone(),
    }
}

async fn list_permissions(State(state): State<Arc<AppState>>) -> ApiResult {
    let policy = state.policy.read();
    Ok(Json(json!({
        "autonomyLevel": state.settings.read().autonomy_level,
        "rules": policy.rules().iter().map(|rule| json!({
            "id": rule.id.as_uuid().to_string(),
            "category": rule.category.as_str(),
            "pattern": rule.pattern,
            "decision": rule.decision.as_str(),
            "note": rule.note,
        })).collect::<Vec<_>>(),
    })))
}

async fn set_permission(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> ApiResult {
    let category = body
        .get("category")
        .and_then(|v| v.as_str())
        .and_then(kaal_core::PermissionCategory::parse)
        .ok_or_else(|| KaalError::InvalidInput("unknown permission category".into()))?;
    let decision = kaal_core::PermissionDecision::parse(
        body.get("decision").and_then(|v| v.as_str()).unwrap_or(""),
    );
    let pattern = body
        .get("pattern")
        .and_then(|v| v.as_str())
        .unwrap_or("*")
        .to_string();
    let mut policy = state.policy.write();
    let mut rules = policy.rules().to_vec();
    rules.retain(|rule| !(rule.category == category && rule.pattern == pattern));
    rules.push(kaal_core::PermissionRule::new(category, &pattern, decision));
    *policy = PermissionPolicy::new(rules, state.settings.read().autonomy_level);
    drop(policy);
    Ok(Json(json!({ "updated": true })))
}

async fn list_approvals(State(state): State<Arc<AppState>>) -> ApiResult {
    let approvals = state.db.pending_approvals().await?;
    Ok(Json(json!({ "approvals": approvals })))
}

async fn decide_approval(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult {
    let id: kaal_core::ApprovalId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid approval id".into()))?;
    let status = match body.get("decision").and_then(|v| v.as_str()) {
        Some("approve") => kaal_core::ApprovalStatus::Approved,
        Some("deny") => kaal_core::ApprovalStatus::Denied,
        _ => return Err(KaalError::InvalidInput("decision must be approve or deny".into()).into()),
    };
    state.db.decide_approval(id, status).await?;
    Ok(Json(json!({ "status": status.as_str() })))
}

async fn check_updates(State(state): State<Arc<AppState>>) -> ApiResult {
    let endpoint = state
        .db
        .get_setting("update.endpoint")
        .await?
        .and_then(|v| v.as_str().map(str::to_string))
        .or_else(|| std::env::var("KAAL_UPDATE_ENDPOINT").ok())
        .unwrap_or_default();
    let public_key = state
        .db
        .get_setting("update.publicKey")
        .await?
        .and_then(|v| v.as_str().map(str::to_string))
        .or_else(|| std::env::var("KAAL_UPDATE_PUBKEY").ok())
        .unwrap_or_default();
    let updater = kaal_updater::Updater::new(
        state.http.clone(),
        endpoint,
        public_key,
        VERSION,
        format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
    );
    match updater.check().await {
        Ok(Some(update)) => Ok(Json(json!({ "update": update }))),
        Ok(None) => Ok(Json(json!({ "update": null }))),
        Err(KaalError::Config(message)) if message.contains("no update endpoint") => {
            Ok(Json(json!({ "update": null, "detail": message })))
        }
        Err(error) => Err(error.into()),
    }
}

async fn events(
    State(state): State<Arc<AppState>>,
) -> Sse<impl futures_util::Stream<Item = std::result::Result<Event, Infallible>>> {
    let receiver = state.events.subscribe();
    let stream = stream::unfold(receiver, |mut receiver| async move {
        loop {
            match receiver.recv().await {
                Ok(event) => {
                    let payload = serde_json::to_value(&event).unwrap_or(Value::Null);
                    let sse = Event::default().json_data(&payload).unwrap_or_default();
                    return Some((Ok(sse), receiver));
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return None,
            }
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

// Silence unused import warnings for types referenced only in some cfgs.
#[allow(dead_code)]
fn _type_anchors(_: SecretString, _: Arc<dyn Connector>) {}
