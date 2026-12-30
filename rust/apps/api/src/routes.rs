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
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tower_http::services::{ServeDir, ServeFile};

use kaal_voice::providers::TextToSpeech;

use crate::state::{
    AppState, BroadcastSink, VERSION, parse_provider_id, provider_summary, seed_provider_models,
    snapshot,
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
        .route(
            "/conversations/{id}",
            delete(delete_conversation).patch(update_conversation),
        )
        .route("/conversations/{id}/messages", get(list_messages))
        .route("/chat", post(chat))
        .route("/memory", get(list_memory).post(add_memory))
        .route("/memory/export", get(export_memory))
        .route("/memory/{id}", delete(delete_memory).patch(update_memory))
        .route("/tasks", get(list_tasks))
        .route("/tasks/{id}", get(task_detail).delete(delete_task))
        .route("/tasks/{id}/cancel", post(cancel_task))
        .route("/tools", get(list_tools))
        .route("/agents", get(list_agents))
        .route("/automations", get(list_automations).post(save_automation))
        .route(
            "/automations/{id}",
            delete(delete_automation).patch(update_automation),
        )
        .route("/automations/{id}/run", post(run_automation))
        .route("/automations/{id}/runs", get(automation_runs))
        .route("/mcp", get(list_mcp).post(save_mcp))
        .route("/mcp/{id}", delete(delete_mcp))
        .route("/mcp/{id}/start", post(start_mcp))
        .route("/mcp/{id}/stop", post(stop_mcp))
        .route("/mcp/{id}/reconnect", post(reconnect_mcp))
        .route(
            "/integrations",
            get(list_integrations).post(save_integration),
        )
        .route(
            "/integrations/{id}",
            delete(delete_integration).patch(patch_integration),
        )
        .route("/integrations/{id}/test", post(test_integration))
        .route(
            "/integrations/{id}/disconnect",
            post(disconnect_integration),
        )
        .route("/integrations/oauth/providers", get(oauth_providers))
        .route("/integrations/oauth/start", post(oauth_start))
        .route("/google/account", get(google_account))
        .route(
            "/google/client",
            get(google_client)
                .post(save_google_client)
                .delete(clear_google_client),
        )
        .route("/google/connect", post(google_connect))
        .route(
            "/google/services/{kind}/authorize",
            post(google_authorize_service),
        )
        .route("/google/flows/{id}", get(google_flow))
        .route("/google/flows/{id}/cancel", post(google_cancel_flow))
        .route("/google/refresh", post(google_refresh))
        .route("/google/disconnect", post(google_disconnect))
        .route("/computer/status", get(computer_status))
        .route("/computer/screenshot", post(computer_screenshot))
        .route("/computer/windows", get(computer_windows))
        .route("/voice/transcribe", post(transcribe))
        .route("/voice/synthesize", post(synthesize))
        .route("/voice/status", get(voice_status))
        .route("/voice/local", get(voice_local))
        .route("/live/respond", post(live_respond))
        .route("/live/speak", post(live_speak))
        .route("/sync/status", get(sync_status))
        .route("/sync/now", post(sync_now))
        .route("/activity", get(activity))
        .route("/settings", get(get_settings).patch(patch_settings))
        .route("/permissions", get(list_permissions).post(set_permission))
        .route("/approvals", get(list_approvals))
        .route("/approvals/{id}", post(decide_approval))
        .route("/stop", post(emergency_stop))
        .route("/system1/route", post(system1_route))
        .route("/agent/steer", post(agent_steer))
        .route("/agent/pause", post(agent_pause))
        .route("/agent/resume", post(agent_resume))
        .route("/agent/takeover", post(agent_takeover))
        .route("/agent/status", get(agent_status))
        .route("/browser/status", get(browser_status))
        .route("/browser/open", post(browser_open))
        .route("/browser/close", post(browser_close))
        .route("/updates/check", post(check_updates))
        .route("/events", get(events))
        .route_layer(middleware::from_fn_with_state(state.clone(), authorize))
        .with_state(state.clone());

    // The provider redirects the browser here, so this route cannot require the
    // session header; the single-use `state` value authenticates it instead.
    let public = Router::new()
        .route("/integrations/oauth/callback", get(oauth_callback))
        .with_state(state.clone());

    Router::new()
        .nest("/api", api.merge(public))
        .fallback_service(
            ServeDir::new(&dist).not_found_service(ServeFile::new(dist.join("index.html"))),
        )
}

fn web_dist() -> std::path::PathBuf {
    std::env::var("KAAL_WEB_DIST")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("apps/web/dist"))
}

/// Loopback token, Host, and Origin check. The token is generated per launch
/// and handed to the webview through the Tauri bootstrap; Host and Origin
/// checks defend against DNS rebinding and cross-site request forgery.
async fn authorize(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    request: axum::extract::Request,
    next: Next,
) -> Response {
    if let Some(host_val) = headers.get(header::HOST) {
        let ok = host_val.to_str().ok().is_some_and(is_allowed_host);
        if !ok {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({"error": {"code": "forbidden_host", "message": "disallowed Host header"}})),
            )
                .into_response();
        }
    }
    if let Some(origin_val) = headers.get(header::ORIGIN) {
        let ok = origin_val.to_str().ok().is_some_and(is_allowed_origin);
        if !ok {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({"error": {"code": "forbidden_origin", "message": "disallowed Origin header"}})),
            )
                .into_response();
        }
    }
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

fn strip_port(host_header: &str) -> Option<&str> {
    let h = host_header.trim();
    if h.is_empty() {
        return None;
    }
    if let Some(rest) = h.strip_prefix('[') {
        let end = rest.find(']')?;
        let host = &h[..=end + 1];
        let after = &rest[end + 1..];
        if after.is_empty() {
            return Some(host);
        }
        let port = after.strip_prefix(':')?;
        if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) {
            return Some(host);
        }
        return None;
    }
    if h.contains(']') {
        return None;
    }
    let colon_count = h.bytes().filter(|&b| b == b':').count();
    if colon_count == 0 {
        return Some(h);
    }
    if colon_count == 1 {
        let (host, port) = h.split_once(':')?;
        if !host.is_empty() && !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) {
            return Some(host);
        }
        return None;
    }
    // Unbracketed IPv6 literal (e.g. "::1") — preserve intact.
    Some(h)
}

fn is_loopback_host(host: &str) -> bool {
    matches!(
        host.to_ascii_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "[::1]" | "::1"
    )
}

fn is_allowed_host(raw_host: &str) -> bool {
    let Some(host) = strip_port(raw_host) else {
        return false;
    };
    if is_loopback_host(host) {
        return true;
    }
    if let Ok(bind) = std::env::var("KAAL_BIND")
        && let Some(configured) = strip_port(bind.trim())
    {
        if !configured.is_empty() && host.eq_ignore_ascii_case(configured) {
            return true;
        }
        if configured == "::1" && host == "[::1]" {
            return true;
        }
    }
    false
}

fn is_allowed_origin(raw_origin: &str) -> bool {
    let lower = raw_origin.trim().to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "tauri://localhost" | "http://tauri.localhost" | "https://tauri.localhost"
    ) {
        return true;
    }
    let Some(rest) = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("https://"))
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return false;
    }
    strip_port(authority).is_some_and(is_loopback_host)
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

async fn update_conversation(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult {
    let id: kaal_core::ConversationId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid conversation id".into()))?;
    let mut conversation = state
        .db
        .get_conversation(id)
        .await?
        .ok_or_else(|| KaalError::NotFound("conversation".into()))?;
    if let Some(title) = body.get("title").and_then(|v| v.as_str()) {
        let trimmed = title.trim();
        if !trimmed.is_empty() {
            conversation.title = trimmed.chars().take(120).collect();
        }
    }
    if let Some(pinned) = body.get("pinned").and_then(|v| v.as_bool()) {
        conversation.pinned = pinned;
    }
    if let Some(archived) = body.get("archived").and_then(|v| v.as_bool()) {
        conversation.archived = archived;
    }
    conversation.updated_at = chrono::Utc::now();
    state.db.update_conversation(&conversation).await?;
    Ok(Json(json!({ "conversation": conversation })))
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

struct TaskTrackingSink {
    state: Arc<AppState>,
    token: CancellationToken,
    tracked_task_id: Arc<parking_lot::Mutex<Option<kaal_core::TaskId>>>,
    inner: BroadcastSink,
}

impl kaal_agent::EventSink for TaskTrackingSink {
    fn emit(&self, event: kaal_core::KaalEvent) {
        if let kaal_core::KaalEvent::TaskUpdated { task } = &event {
            let mut slot = self.tracked_task_id.lock();
            if slot.is_none() {
                *slot = Some(task.id);
                self.state.register_run(task.id, self.token.clone());
            }
        }
        self.inner.emit(event);
    }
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
        let cancel_token = state_clone.child_run_token();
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
            let broadcast = BroadcastSink {
                sender: state_clone.events.clone(),
            };
            let turn_res = tokio::select! {
                biased;
                _ = cancel_token.cancelled() => {
                    let _ = tx.send(json!({
                        "type": "error",
                        "message": "run cancelled",
                    }));
                    return;
                }
                res = run_turn(
                    provider.as_ref(),
                    &model_id,
                    &state_clone.db,
                    &state_clone.memory,
                    &broadcast,
                    conversation_id,
                    &text,
                    &mut sink,
                    settings.max_context_tokens.min(4_000) as usize,
                ) => res,
            };
            match turn_res {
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
            let tracked_task_id = Arc::new(parking_lot::Mutex::new(None));
            let events = TaskTrackingSink {
                state: state_clone.clone(),
                token: cancel_token.clone(),
                tracked_task_id: tracked_task_id.clone(),
                inner: BroadcastSink {
                    sender: state_clone.events.clone(),
                },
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
            )
            .with_steering(state_clone.steering.clone());
            let approvals: Box<dyn ApprovalHandler> = if settings.autonomy_level >= 3 {
                Box::new(kaal_agent::AutoApprove)
            } else {
                Box::new(SuspendForUser)
            };
            let user_msg = kaal_core::Message::new(conversation_id, kaal_core::Role::User, &text);
            let _ = state_clone.db.insert_message(&user_msg).await;
            let run_result = runtime
                .run(
                    &text,
                    mode,
                    Some(conversation_id),
                    approvals.as_ref(),
                    cancel_token,
                )
                .await;
            if let Some(task_id) = tracked_task_id.lock().take() {
                state_clone.unregister_run(task_id);
            }
            match run_result {
                Ok(outcome) => {
                    let task = outcome.task();
                    let payload = match &outcome {
                        kaal_agent::RunOutcome::Completed {
                            answer,
                            verification,
                            ..
                        } => {
                            let mut assistant_msg = kaal_core::Message::new(
                                conversation_id,
                                kaal_core::Role::Assistant,
                                answer,
                            );
                            assistant_msg.model = Some(model_id.clone());
                            let _ = state_clone.db.insert_message(&assistant_msg).await;
                            json!({
                                "type": "done",
                                "content": answer,
                                "verification": verification,
                                "taskId": task.id.as_uuid().to_string(),
                                "status": task.status.as_str(),
                                "model": model_id,
                            })
                        }
                        kaal_agent::RunOutcome::Plan { plan, .. } => {
                            let mut assistant_msg = kaal_core::Message::new(
                                conversation_id,
                                kaal_core::Role::Assistant,
                                plan,
                            );
                            assistant_msg.model = Some(model_id.clone());
                            let _ = state_clone.db.insert_message(&assistant_msg).await;
                            json!({
                                "type": "done",
                                "content": plan,
                                "taskId": task.id.as_uuid().to_string(),
                                "status": "planned",
                                "model": model_id,
                            })
                        }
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
        .map(str::trim)
        .filter(|s| !s.is_empty())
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
                .filter_map(|t| {
                    t.as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                })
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
        let trimmed = content.trim();
        if trimmed.is_empty() {
            return Err(KaalError::InvalidInput("content cannot be empty".into()).into());
        }
        let redacted = kaal_core::text::redact_secrets(trimmed);
        item.content = redacted.clone();
        item.content_hash = kaal_core::text::content_hash(&redacted);
    }
    if let Some(importance) = body.get("importance").and_then(|v| v.as_f64()) {
        item.importance = (importance as f32).clamp(0.0, 1.0);
    }
    if let Some(kind) = body.get("kind").and_then(|v| v.as_str()) {
        item.kind = kaal_core::MemoryKind::parse(kind).unwrap_or(item.kind);
    }
    if let Some(tags) = body.get("tags").and_then(|v| v.as_array()) {
        item.tags = tags
            .iter()
            .filter_map(|t| {
                t.as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            })
            .collect();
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

async fn cancel_task(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    let id: kaal_core::TaskId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid task id".into()))?;
    let mut task = state
        .db
        .get_task(id)
        .await?
        .ok_or_else(|| KaalError::NotFound("task".into()))?;
    let live_cancelled = state.cancel_run(id);
    if !matches!(
        task.status,
        kaal_core::TaskStatus::Completed
            | kaal_core::TaskStatus::Failed
            | kaal_core::TaskStatus::Cancelled
    ) {
        task.status = kaal_core::TaskStatus::Cancelled;
        task.error = Some("cancelled by user".into());
        task.completed_at = Some(chrono::Utc::now());
        task.updated_at = chrono::Utc::now();
        state.db.update_task(&task).await?;
        let _ = state
            .events
            .send(kaal_core::KaalEvent::TaskUpdated { task: task.clone() });
        state
            .audit
            .record(kaal_security::audit::entry(
                "task.cancelled",
                kaal_core::PermissionCategory::Admin,
                Some(task.id.as_uuid().to_string()),
                "cancelled",
                Some(format!("live_cancelled={live_cancelled}")),
            ))
            .await;
        state
            .db
            .log_execution(
                "task",
                "user",
                "task cancelled",
                Some(&task.objective),
                Some(task.id),
                true,
            )
            .await
            .ok();
    }
    Ok(Json(
        json!({ "task": task, "liveCancelled": live_cancelled }),
    ))
}

async fn delete_task(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    let id: kaal_core::TaskId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid task id".into()))?;
    state.db.delete_task(id).await?;
    Ok(Json(json!({ "deleted": true })))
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

async fn update_automation(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult {
    let id: kaal_core::AutomationId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid automation id".into()))?;
    let mut job = state
        .db
        .get_automation(id)
        .await?
        .ok_or_else(|| KaalError::NotFound("automation".into()))?;
    let now = chrono::Utc::now();
    if let Some(name) = body.get("name").and_then(|v| v.as_str()) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(KaalError::InvalidInput("name cannot be empty".into()).into());
        }
        job.name = trimmed.to_string();
    }
    if let Some(desc) = body.get("description") {
        job.description = desc
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
    }
    if let Some(enabled) = body.get("enabled").and_then(|v| v.as_bool()) {
        job.enabled = enabled;
    }
    if let Some(trigger_val) = body.get("trigger") {
        job.trigger = parse_trigger(trigger_val)?;
    }
    job.next_run_at = if job.enabled {
        kaal_automation::next_run_for(&job.trigger, now)
    } else {
        None
    };
    job.updated_at = now;
    kaal_automation::validate_job(&job)?;
    state.db.upsert_automation(&job).await?;
    Ok(Json(json!({ "automation": job })))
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
    let specs = state.tools.specs();
    Ok(Json(json!({
        "servers": servers.iter().map(|server| {
            let prefix = kaal_mcp::tool_prefix(&server.name);
            json!({
            "id": server.id.as_uuid().to_string(),
            "name": server.name,
            "transport": match server.transport { kaal_core::McpTransport::Stdio => "stdio", _ => "http" },
            "command": server.command,
            "args": server.args,
            "url": server.url,
            "enabled": server.enabled,
            "trusted": server.trusted,
            "running": running.contains_key(&server.id.as_uuid().to_string()),
            "toolCount": specs.iter().filter(|t| t.name.starts_with(&prefix)).count(),
        })
        }).collect::<Vec<_>>(),
        "tools": specs.iter().filter(|t| t.category == kaal_core::ToolCategory::Mcp).map(|t| json!({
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
    if body.name.trim().is_empty() {
        return Err(KaalError::InvalidInput("MCP server name is required".into()).into());
    }
    if body
        .command
        .as_deref()
        .is_some_and(|command| command.trim().is_empty())
    {
        return Err(KaalError::InvalidInput("stdio MCP servers need a command".into()).into());
    }
    if let Some(url) = body.url.as_deref() {
        kaal_mcp::check_remote_url(url)?;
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

/// Stop and start one server: the only way to pick up a changed command,
/// environment or token without restarting the whole app.
async fn reconnect_mcp(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    let id: kaal_core::McpServerId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid server id".into()))?;
    let server = state
        .db
        .get_mcp_server(id)
        .await?
        .ok_or_else(|| KaalError::NotFound("mcp server".into()))?;
    state
        .stop_mcp_server(&server.id.as_uuid().to_string())
        .await;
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
        "configured": configured.iter().map(integration_json).collect::<Vec<_>>(),
    })))
}

/// Status is derived, never optimistic: `connected` only after a verified call.
pub(crate) fn integration_status(config: &kaal_core::IntegrationConfig) -> &'static str {
    if !config.enabled {
        "disabled"
    } else if config.connected {
        "connected"
    } else if config.last_error.is_some() {
        if config
            .last_error
            .as_deref()
            .is_some_and(|error| error.to_ascii_lowercase().contains("re-author"))
        {
            "expired"
        } else {
            "error"
        }
    } else {
        "disconnected"
    }
}

fn integration_json(config: &kaal_core::IntegrationConfig) -> Value {
    json!({
        "id": config.id.as_uuid().to_string(),
        "kind": config.kind.as_str(),
        "name": config.display_name,
        "enabled": config.enabled,
        "connected": config.connected,
        "status": integration_status(config),
        "settings": public_settings(&config.settings),
        "lastError": config.last_error,
        "lastCheckedAt": config.last_checked_at,
        "hasCredential": config.credential_key.is_some(),
        "actions": action_names(config.kind),
        "createdAt": config.created_at,
    })
}

/// Setting names that hold a credential rather than configuration. They are
/// never returned to the page and never persisted in SQLite.
fn is_secret_setting(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "secret"
            | "client_secret"
            | "token"
            | "api_key"
            | "apikey"
            | "password"
            | "bearer"
            | "access_token"
            | "refresh_token"
            | "connection_string"
    )
}

fn public_settings(
    settings: &std::collections::BTreeMap<String, String>,
) -> std::collections::BTreeMap<String, String> {
    settings
        .iter()
        .filter(|(key, _)| !is_secret_setting(key))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

pub(crate) fn action_names(kind: kaal_core::IntegrationKind) -> Vec<&'static str> {
    kaal_integrations::catalog_actions(kaal_api_kind(kind))
}

fn kaal_api_kind(kind: kaal_core::IntegrationKind) -> kaal_integrations::IntegrationKind {
    crate::state::map_kind(kind)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IntegrationBody {
    /// Present when updating an existing integration; absent when creating one.
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    settings: Option<std::collections::BTreeMap<String, String>>,
    #[serde(default)]
    secret: Option<String>,
    #[serde(default)]
    enabled: Option<bool>,
}

/// Create or update an integration.
///
/// The credential is written to the vault before anything is persisted, an
/// existing credential is never dropped by an update that omits the secret, and
/// the result always records what the provider actually said.
async fn save_integration(
    State(state): State<Arc<AppState>>,
    Json(body): Json<IntegrationBody>,
) -> ApiResult {
    let existing = match body.id.as_deref() {
        Some(id) => {
            let id: kaal_core::IntegrationId = id
                .parse()
                .map_err(|_| KaalError::InvalidInput("invalid integration id".into()))?;
            Some(
                state
                    .db
                    .get_integration(id)
                    .await?
                    .ok_or_else(|| KaalError::NotFound("integration".into()))?,
            )
        }
        None => None,
    };

    let kind = match (&existing, body.kind.as_deref()) {
        (Some(config), None) => config.kind,
        (_, Some(raw)) => kaal_core::IntegrationKind::parse(raw)
            .ok_or_else(|| KaalError::InvalidInput(format!("unknown integration `{raw}`")))?,
        (None, None) => {
            return Err(KaalError::InvalidInput("an integration kind is required".into()).into());
        }
    };

    // One live connection per kind: two GitHub accounts would register the same
    // tool names and silently shadow each other.
    let connected_same_kind = state
        .db
        .list_integrations()
        .await?
        .into_iter()
        .filter(|config| config.kind == kind && config.connected)
        .find(|config| {
            existing
                .as_ref()
                .map(|current| current.id != config.id)
                .unwrap_or(true)
        });
    if let Some(other) = connected_same_kind {
        return Err(KaalError::InvalidInput(format!(
            "`{}` is already connected. Disconnect it before adding another {} connection.",
            other.display_name,
            kind.display_name()
        ))
        .into());
    }

    let now = chrono::Utc::now();
    let id = existing
        .as_ref()
        .map(|config| config.id)
        .unwrap_or_else(kaal_core::IntegrationId::new);
    let submitted_settings = body
        .settings
        .clone()
        .or_else(|| existing.as_ref().map(|c| c.settings.clone()))
        .unwrap_or_default();
    let mut config = kaal_core::IntegrationConfig {
        id,
        kind,
        display_name: body
            .name
            .clone()
            .filter(|name| !name.trim().is_empty())
            .or_else(|| existing.as_ref().map(|c| c.display_name.clone()))
            .unwrap_or_else(|| kind.display_name().to_string()),
        // A credential pasted into a settings field is dropped: secrets belong
        // in the vault, never in SQLite or the page.
        settings: public_settings(&submitted_settings),
        credential_key: existing
            .as_ref()
            .and_then(|c| c.credential_key.clone())
            .or_else(|| Some(format!("integration:{}", id.as_uuid()))),
        enabled: body.enabled.unwrap_or(true),
        connected: false,
        last_checked_at: None,
        last_error: None,
        created_at: existing.as_ref().map(|c| c.created_at).unwrap_or(now),
        updated_at: now,
    };

    if let Some(secret) = body
        .secret
        .as_ref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        if let Some(key) = config.credential_key.as_deref() {
            state.vault.set(key, secret)?;
        }
    }

    let mapped = kaal_integrations::IntegrationConfig {
        id: config.id.as_uuid().to_string(),
        kind: crate::state::map_kind(config.kind),
        name: config.display_name.clone(),
        settings: config.settings.clone(),
        credential_key: config.credential_key.clone(),
        enabled: config.enabled,
    };
    kaal_integrations::validate_config(&mapped)?;

    let detail = verify_and_record_state(&state, &mut config).await;
    state.db.upsert_integration(&config).await?;
    Ok(Json(json!({
        "integration": integration_json(&config),
        "connected": config.connected,
        "detail": detail,
        "error": config.last_error,
    })))
}

/// Run the connector's own verification call and record the outcome on `config`.
/// Registers or removes the agent tools to match the verified state.
pub async fn verify_and_record_state(
    state: &Arc<AppState>,
    config: &mut kaal_core::IntegrationConfig,
) -> Option<String> {
    verify_and_record_state_with(state, config, state.http.clone()).await
}

/// Verification with an explicit transport (used by tests and by account
/// refreshes that already hold one).
pub async fn verify_and_record_state_with(
    state: &Arc<AppState>,
    config: &mut kaal_core::IntegrationConfig,
    http: Arc<dyn kaal_core::HttpTransport>,
) -> Option<String> {
    config.last_checked_at = Some(chrono::Utc::now());
    if !config.enabled {
        config.connected = false;
        config.last_error = None;
        state.unregister_integration_tools(config.kind);
        return None;
    }
    match crate::state::build_connector(config, state.vault.clone(), http) {
        Err(error) => {
            config.connected = false;
            config.last_error = Some(error.to_string());
            state.unregister_integration_tools(config.kind);
            Some(error.to_string())
        }
        Ok(connector) => match connector.test().await {
            Ok(detail) => {
                config.connected = true;
                config.last_error = None;
                state.register_integration_tools(&connector);
                Some(detail)
            }
            Err(error) => {
                config.connected = false;
                config.last_error = Some(error.to_string());
                state.unregister_integration_tools(config.kind);
                Some(error.to_string())
            }
        },
    }
}

async fn test_integration(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    let id: kaal_core::IntegrationId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid integration id".into()))?;
    let mut config = state
        .db
        .get_integration(id)
        .await?
        .ok_or_else(|| KaalError::NotFound("integration".into()))?;
    let detail = verify_and_record_state(&state, &mut config).await;
    state.db.upsert_integration(&config).await?;
    Ok(Json(json!({
        "ok": config.connected,
        "integration": integration_json(&config),
        "detail": detail,
        "error": config.last_error,
    })))
}

/// Update an existing integration (name, settings, secret, enabled).
async fn patch_integration(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(mut body): Json<IntegrationBody>,
) -> ApiResult {
    body.id = Some(id);
    save_integration(State(state), Json(body)).await
}

/// Forget the stored credential but keep the configuration for later reuse.
async fn disconnect_integration(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult {
    let id: kaal_core::IntegrationId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid integration id".into()))?;
    let mut config = state
        .db
        .get_integration(id)
        .await?
        .ok_or_else(|| KaalError::NotFound("integration".into()))?;
    if let Some(key) = config.credential_key.clone() {
        state.vault.delete(&key)?;
    }
    config.connected = false;
    config.last_error = None;
    config.last_checked_at = Some(chrono::Utc::now());
    config.updated_at = chrono::Utc::now();
    state.unregister_integration_tools(config.kind);
    state.db.upsert_integration(&config).await?;
    Ok(Json(
        json!({ "integration": integration_json(&config), "disconnected": true }),
    ))
}

async fn delete_integration(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult {
    let id: kaal_core::IntegrationId = id
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid integration id".into()))?;
    let config = state
        .db
        .get_integration(id)
        .await?
        .ok_or_else(|| KaalError::NotFound("integration".into()))?;
    // Remove the secret and the agent tools before the row, so no orphan secret
    // and no callable tool survives a deletion.
    if let Some(key) = config.credential_key.as_deref() {
        state.vault.delete(key)?;
    }
    state.unregister_integration_tools(config.kind);
    state.db.delete_integration(id).await?;
    Ok(Json(json!({ "deleted": true })))
}

// ---------------------------------------------------------------------------
// OAuth sign-in
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OAuthStartBody {
    kind: String,
    client_id: String,
    client_secret: String,
    redirect_uri: String,
    #[serde(default)]
    settings: std::collections::BTreeMap<String, String>,
}

/// Which connectors can be connected with a browser sign-in.
async fn oauth_providers() -> ApiResult {
    Ok(Json(json!({
        "providers": kaal_core::IntegrationKind::ALL
            .iter()
            .filter(|kind| crate::oauth::supports(**kind))
            .map(|kind| json!({
                "kind": kind.as_str(),
                "name": kind.display_name(),
                "scopes": kind.required_scopes(),
            }))
            .collect::<Vec<_>>()
    })))
}

async fn oauth_start(
    State(state): State<Arc<AppState>>,
    Json(body): Json<OAuthStartBody>,
) -> ApiResult {
    let kind = kaal_core::IntegrationKind::parse(&body.kind)
        .ok_or_else(|| KaalError::InvalidInput(format!("unknown integration `{}`", body.kind)))?;
    let flow = state.oauth.start_with_settings(
        kind,
        &body.client_id,
        &body.client_secret,
        &body.redirect_uri,
        body.settings,
    )?;
    Ok(Json(json!({
        "url": flow.url,
        "state": flow.state,
        "redirectUri": flow.redirect_uri,
    })))
}

#[derive(Deserialize)]
struct OAuthCallbackQuery {
    state: String,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
}

/// Public loopback callback. The single-use `state` value is the credential;
/// nothing else is accepted, and the secret stays on this machine.
async fn oauth_callback(
    State(state): State<Arc<AppState>>,
    Query(query): Query<OAuthCallbackQuery>,
) -> axum::response::Html<String> {
    let provider_error = query
        .error
        .clone()
        .or_else(|| query.error_description.clone());
    let outcome = crate::oauth::complete(
        &state.oauth,
        state.http.clone(),
        &query.state,
        query.code.as_deref(),
        provider_error.as_deref(),
    )
    .await;
    match outcome {
        Err(error) => oauth_page(false, "Connection failed", &error.to_string()),
        Ok(completed) => {
            let name = completed.display_name.clone();
            match crate::oauth::persist(&state, completed).await {
                Err(error) => oauth_page(false, "Connection failed", &error.to_string()),
                Ok(config) => {
                    state.emit(kaal_core::KaalEvent::IntegrationStatus {
                        integration_id: config.id,
                        connected: config.connected,
                        detail: config.last_error.clone(),
                    });
                    if config.connected {
                        oauth_page(
                            true,
                            &format!("{name} connected"),
                            "The account was verified with a real API call. You can close this window.",
                        )
                    } else {
                        oauth_page(
                            false,
                            "Signed in, but verification failed",
                            config.last_error.as_deref().unwrap_or(
                                "The provider accepted the sign-in but the verification call failed.",
                            ),
                        )
                    }
                }
            }
        }
    }
}

/// A self-contained page: no scripts from the network, no reflected markup.
fn oauth_page(ok: bool, title: &str, detail: &str) -> axum::response::Html<String> {
    let accent = if ok { "#34d399" } else { "#f87171" };
    let body = format!(
        r#"<!doctype html><html><head><meta charset='utf-8'><title>KAAL</title>
<style>
  body {{ margin: 0; height: 100vh; display: grid; place-items: center;
         background: #08090d; color: #eceef5;
         font-family: 'Segoe UI', system-ui, sans-serif; }}
  main {{ max-width: 440px; padding: 32px; text-align: center; }}
  h1 {{ font-size: 18px; font-weight: 600; margin: 0 0 10px; color: {accent}; }}
  p {{ margin: 0; color: #9aa1b4; font-size: 14px; line-height: 1.6; }}
  button {{ margin-top: 22px; padding: 9px 18px; border-radius: 10px;
            border: 1px solid #2a2f3d; background: #161a24; color: #eceef5;
            font-size: 13px; cursor: pointer; }}
</style></head><body><main>
<h1>{title}</h1><p>{detail}</p>
<button onclick='window.close()'>Close this window</button>
</main></body></html>"#,
        accent = accent,
        title = escape_html(title),
        detail = escape_html(detail),
    );
    axum::response::Html(body)
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

// ---------------------------------------------------------------------------
// Google account (native browser sign-in)
// ---------------------------------------------------------------------------

/// The Connected Accounts view: identity, granted permissions and services.
async fn google_account(State(state): State<Arc<AppState>>) -> ApiResult {
    let view = crate::google_oauth::account_view(&state).await?;
    Ok(Json(serde_json::to_value(view)?))
}

async fn google_client(State(state): State<Arc<AppState>>) -> ApiResult {
    let view = crate::google_oauth::client_view(&state).await;
    Ok(Json(serde_json::to_value(view)?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleClientBody {
    client_id: String,
    #[serde(default)]
    client_secret: Option<String>,
}

/// Save the local OAuth client id (and optional secret, which goes to the vault).
async fn save_google_client(
    State(state): State<Arc<AppState>>,
    Json(body): Json<GoogleClientBody>,
) -> ApiResult {
    let view =
        crate::google_oauth::save_client(&state, &body.client_id, body.client_secret.as_deref())
            .await?;
    Ok(Json(serde_json::to_value(view)?))
}

async fn clear_google_client(State(state): State<Arc<AppState>>) -> ApiResult {
    let view = crate::google_oauth::clear_client(&state).await?;
    Ok(Json(serde_json::to_value(view)?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleConnectBody {
    #[serde(default)]
    services: Vec<String>,
}

fn parse_services(raw: &[String]) -> Result<Vec<crate::google_oauth::GoogleService>> {
    raw.iter()
        .map(|value| {
            crate::google_oauth::GoogleService::parse(value).ok_or_else(|| {
                KaalError::InvalidInput(format!(
                    "`{value}` is not a Google service KAAL knows (gmail, google_drive, \
                     google_calendar, google_sheets)"
                ))
            })
        })
        .collect()
}

/// Start "Connect Google". Identity scopes only unless services are named.
async fn google_connect(
    State(state): State<Arc<AppState>>,
    Json(body): Json<GoogleConnectBody>,
) -> ApiResult {
    let services = parse_services(&body.services)?;
    let flow =
        crate::google_oauth::start_flow(&state, crate::google_oauth::Purpose::Connect { services })
            .await?;
    Ok(Json(serde_json::to_value(flow)?))
}

/// Add one service's permission to the connected account (incremental consent).
async fn google_authorize_service(
    State(state): State<Arc<AppState>>,
    Path(kind): Path<String>,
) -> ApiResult {
    let service = crate::google_oauth::GoogleService::parse(&kind).ok_or_else(|| {
        KaalError::InvalidInput(format!("`{kind}` is not a Google service KAAL knows"))
    })?;
    if crate::google_oauth::GoogleAccount::load(&state.db)
        .await?
        .is_none()
    {
        return Err(KaalError::Auth(
            "Connect a Google account first, then authorize services one at a time.".into(),
        )
        .into());
    }
    let flow = crate::google_oauth::start_flow(
        &state,
        crate::google_oauth::Purpose::AuthorizeService(service),
    )
    .await?;
    Ok(Json(serde_json::to_value(flow)?))
}

async fn google_flow(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult {
    let flow = crate::google_oauth::flow_view(&state, &id)?;
    Ok(Json(serde_json::to_value(flow)?))
}

async fn google_cancel_flow(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult {
    let flow = crate::google_oauth::cancel_flow(&state, &id)?;
    Ok(Json(serde_json::to_value(flow)?))
}

/// Re-verify the account and every authorized service with real API calls.
async fn google_refresh(State(state): State<Arc<AppState>>) -> ApiResult {
    match crate::google_oauth::refresh_account(&state).await {
        Ok(view) => Ok(Json(json!({ "account": view, "ok": true }))),
        Err(error) => Err(error.into()),
    }
}

/// Revoke the grant at Google, delete every stored token and stop the tools.
async fn google_disconnect(State(state): State<Arc<AppState>>) -> ApiResult {
    let report = crate::google_oauth::disconnect(&state).await?;
    Ok(Json(serde_json::to_value(report)?))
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

/// The stored OpenAI key used for Whisper/TTS, when a provider has one.
async fn openai_voice_key(state: &AppState) -> Option<kaal_security::SecretString> {
    state
        .db
        .list_providers()
        .await
        .ok()?
        .into_iter()
        .find(|provider| provider.kind == ProviderKind::OpenAi)
        .and_then(|provider| provider.credential_key)
        .and_then(|key| state.vault.get(&key).ok().flatten())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VoiceStatusQuery {
    /// Reported by the webview, the only place that can see installed voices.
    #[serde(default)]
    system_tts: Option<bool>,
    #[serde(default)]
    system_stt: Option<bool>,
}

async fn voice_status(
    State(state): State<Arc<AppState>>,
    Query(query): Query<VoiceStatusQuery>,
) -> ApiResult {
    let voice = state.settings.read().voice.clone();
    let has_key = openai_voice_key(&state).await.is_some();
    let capabilities = kaal_voice::capabilities(kaal_voice::Probe {
        data_dir: &state.data_dir,
        stt_provider: &voice.stt_provider,
        tts_provider: &voice.tts_provider,
        local_binary: voice.local_stt_binary.as_deref(),
        local_model: voice.local_stt_model.as_deref(),
        openai_key: has_key,
        system_tts: query.system_tts,
        system_stt: query.system_stt,
    });
    let local_tts = kaal_voice::local_tts::discover(&state.data_dir);
    Ok(Json(json!({
        "capabilities": capabilities,
        "localTts": local_tts,
        "preferences": voice,
        "openaiKey": has_key,
        "wakeWord": voice.wake_word,
        "handsFree": voice.hands_free,
    })))
}

/// Re-probe the machine for whisper.cpp after the user installs it.
async fn voice_local(State(state): State<Arc<AppState>>) -> ApiResult {
    let voice = state.settings.read().voice.clone();
    let status = kaal_voice::LocalWhisper::discover(
        &state.data_dir,
        voice.local_stt_binary.as_deref(),
        voice.local_stt_model.as_deref(),
    );
    Ok(Json(
        json!({ "local": status, "modelsDir": state.data_dir.join("models") }),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TranscribeBody {
    audio_base64: String,
    #[serde(default)]
    mime: Option<String>,
    /// Overrides the saved preference for this request.
    #[serde(default)]
    provider: Option<String>,
}

async fn transcribe(
    State(state): State<Arc<AppState>>,
    Json(body): Json<TranscribeBody>,
) -> ApiResult {
    let voice = state.settings.read().voice.clone();
    let provider = body
        .provider
        .clone()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| voice.stt_provider.clone());
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(body.audio_base64.trim())
        .map_err(|_| KaalError::InvalidInput("audio is not valid base64".into()))?;
    if bytes.is_empty() {
        return Err(KaalError::InvalidInput("no audio was captured".into()).into());
    }
    let audio = kaal_voice::providers::AudioInput {
        bytes,
        mime: body.mime.unwrap_or_else(|| "audio/webm".into()),
        sample_rate: 16_000,
    };
    let local = kaal_voice::LocalWhisper::discover(
        &state.data_dir,
        voice.local_stt_binary.as_deref(),
        voice.local_stt_model.as_deref(),
    );
    let key = openai_voice_key(&state).await;
    // `auto` prefers the free local model, then the cloud one, so the endpoint
    // never demands a key that the machine does not need.
    let chosen = match provider.as_str() {
        "local-whisper" => "local-whisper",
        "openai-whisper" | "openai" => "openai-whisper",
        "auto" if local.available => "local-whisper",
        "auto" if key.is_some() => "openai-whisper",
        "auto" => {
            return Err(KaalError::Config(format!(
                "no speech recognizer is available. {} Or add an OpenAI provider key.",
                local.detail
            ))
            .into());
        }
        "browser" | "browser-stt" => {
            return Err(KaalError::InvalidInput(
                "the system recognizer runs in the window, not through this endpoint".into(),
            )
            .into());
        }
        other => {
            return Err(KaalError::InvalidInput(format!(
                "unknown transcription provider `{other}`"
            ))
            .into());
        }
    };
    let stt: Arc<dyn kaal_voice::SpeechToText> = match chosen {
        "local-whisper" => Arc::new(kaal_voice::LocalWhisper::from_preferences(
            &state.data_dir,
            voice.local_stt_binary.as_deref(),
            voice.local_stt_model.as_deref(),
        )?),
        _ => {
            let key = key.ok_or_else(|| {
                KaalError::Config(
                    "cloud transcription needs an OpenAI provider key (Settings → Providers)"
                        .into(),
                )
            })?;
            Arc::new(kaal_voice::providers::OpenAiWhisper::new(
                state.http.clone(),
                "https://api.openai.com/v1",
                key,
                "whisper-1",
            ))
        }
    };
    let transcript = stt.transcribe(audio).await?;
    Ok(Json(json!({
        "text": transcript.text,
        "confidence": transcript.confidence,
        "provider": chosen,
    })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SynthesizeBody {
    text: String,
    #[serde(default)]
    voice: Option<String>,
    #[serde(default)]
    rate: Option<f32>,
    #[serde(default)]
    prefer_local: Option<bool>,
}

async fn synthesize_with_fallback(
    state: &Arc<AppState>,
    text: &str,
    voice: Option<&str>,
    rate: f32,
    prefer_local: bool,
) -> std::result::Result<(kaal_voice::AudioClip, &'static str), String> {
    if !prefer_local && let Some(key) = openai_voice_key(state).await {
        let tts = kaal_voice::providers::OpenAiTts::new(
            state.http.clone(),
            "https://api.openai.com/v1",
            key,
            "gpt-4o-mini-tts",
        );
        let openai_voice = voice.and_then(|v| {
            const KNOWN: &[&str] = &[
                "alloy", "ash", "coral", "echo", "fable", "nova", "onyx", "sage", "shimmer",
                "ballad", "verse",
            ];
            let lower = v.trim().to_ascii_lowercase();
            KNOWN.iter().copied().find(|name| *name == lower)
        });
        match tts.synthesize(text, openai_voice, rate).await {
            Ok(clip) => return Ok((clip, "openai-tts")),
            Err(error) => {
                tracing::warn!("OpenAI TTS failed, trying local fallback: {error}");
            }
        }
    }
    match kaal_voice::local_tts::synthesize(&state.data_dir, text, voice, rate).await {
        Ok(clip) => {
            let engine = if kaal_voice::local_tts::discover(&state.data_dir)
                .engine
                .as_deref()
                == Some("piper")
            {
                "piper"
            } else {
                "windows-sapi"
            };
            Ok((clip, engine))
        }
        Err(error) => Err(error.to_string()),
    }
}

async fn synthesize(
    State(state): State<Arc<AppState>>,
    Json(body): Json<SynthesizeBody>,
) -> ApiResult {
    let rate = body.rate.unwrap_or(state.settings.read().voice.speech_rate);
    let prefer_local = body.prefer_local.unwrap_or(false);
    match synthesize_with_fallback(
        &state,
        &body.text,
        body.voice.as_deref(),
        rate,
        prefer_local,
    )
    .await
    {
        Ok((clip, provider)) => Ok(Json(json!({
            "mime": clip.mime,
            "audioBase64": base64::engine::general_purpose::STANDARD.encode(&clip.bytes),
            "provider": provider,
        }))),
        Err(reason) => Ok(Json(json!({
            "useSystemTts": true,
            "text": body.text,
            "reason": reason,
        }))),
    }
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
#[serde(rename_all = "camelCase")]
struct SpeakBody {
    text: String,
    #[serde(default)]
    voice: Option<String>,
    #[serde(default)]
    rate: Option<f32>,
    #[serde(default)]
    prefer_local: Option<bool>,
}

/// Speak through cloud TTS (when configured) or free local TTS (Piper / Windows SAPI).
/// Only when no backend synthesizer can run does the caller receive `useSystemTts: true`.
async fn live_speak(State(state): State<Arc<AppState>>, Json(body): Json<SpeakBody>) -> ApiResult {
    let rate = body.rate.unwrap_or(state.settings.read().voice.speech_rate);
    let prefer_local = body.prefer_local.unwrap_or(false);
    match synthesize_with_fallback(
        &state,
        &body.text,
        body.voice.as_deref(),
        rate,
        prefer_local,
    )
    .await
    {
        Ok((clip, provider)) => Ok(Json(json!({
            "mime": clip.mime,
            "audioBase64": base64::engine::general_purpose::STANDARD.encode(&clip.bytes),
            "provider": provider,
            "events": [],
        }))),
        Err(reason) => Ok(Json(json!({
            "useSystemTts": true,
            "text": body.text,
            "reason": reason,
        }))),
    }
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
    let current = state.settings.read().clone();
    let mut settings: AppSettings = merge_settings(&current, &body)?;
    settings.voice.normalize();
    if settings.launch_at_startup != current.launch_at_startup {
        crate::startup::apply(settings.launch_at_startup)?;
    }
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

fn conflict_response(code: &str, message: impl Into<String>) -> Response {
    (
        StatusCode::CONFLICT,
        Json(json!({ "error": { "code": code, "message": message.into() } })),
    )
        .into_response()
}

async fn settle_linked_task_and_step(
    state: &Arc<AppState>,
    approval: &kaal_core::ApprovalRequest,
    step_status: kaal_core::StepStatus,
    task_status: kaal_core::TaskStatus,
    reason: &str,
    now: chrono::DateTime<chrono::Utc>,
) {
    let Some(task_id) = approval.task_id else {
        return;
    };
    if let Some(step_id) = approval.step_id
        && let Ok(steps) = state.db.list_steps(task_id).await
        && let Some(mut step) = steps.into_iter().find(|s| s.id == step_id)
    {
        step.status = step_status;
        step.error = Some(reason.into());
        step.finished_at = Some(now);
        let _ = state.db.update_step(&step).await;
    }
    if let Ok(Some(mut task)) = state.db.get_task(task_id).await
        && !task.status.is_terminal()
    {
        task.status = task_status;
        task.error = Some(reason.into());
        task.completed_at = Some(now);
        task.updated_at = now;
        if state.db.update_task(&task).await.is_ok() {
            let _ = state
                .events
                .send(kaal_core::KaalEvent::TaskUpdated { task });
        }
    }
}

async fn emergency_stop(State(state): State<Arc<AppState>>) -> ApiResult {
    let cancelled_runs = state.cancel_all_runs();
    let stopped_mcp = state.stop_all_mcp_servers().await;
    state
        .audit
        .record(kaal_security::audit::entry(
            "system.emergency_stop",
            kaal_core::PermissionCategory::Admin,
            None,
            "stopped",
            Some(format!(
                "cancelled_runs={cancelled_runs}, stopped_mcp={stopped_mcp}"
            )),
        ))
        .await;
    Ok(Json(json!({
        "stopped": true,
        "cancelledRuns": cancelled_runs,
        "stoppedMcpServers": stopped_mcp,
    })))
}

async fn decide_approval(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let id: kaal_core::ApprovalId = match id.parse() {
        Ok(id) => id,
        Err(_) => {
            return ApiError(KaalError::InvalidInput("invalid approval id".into())).into_response();
        }
    };
    let status = match body.get("decision").and_then(|v| v.as_str()) {
        Some("approve") => kaal_core::ApprovalStatus::Approved,
        Some("deny") => kaal_core::ApprovalStatus::Denied,
        _ => {
            return ApiError(KaalError::InvalidInput(
                "decision must be approve or deny".into(),
            ))
            .into_response();
        }
    };

    let _guard = state.approval_lock.lock().await;
    let pending = match state.db.pending_approvals().await {
        Ok(list) => list,
        Err(error) => return ApiError(error).into_response(),
    };
    let Some(approval) = pending.into_iter().find(|a| a.id == id) else {
        return conflict_response(
            "approval_not_pending",
            "approval does not exist or has already been decided",
        );
    };

    let now = chrono::Utc::now();
    let expected = kaal_security::action_hash(&approval.tool, &approval.arguments);
    if !kaal_security::constant_time_eq(approval.action_hash.as_bytes(), expected.as_bytes()) {
        let _ = state
            .db
            .decide_approval(id, kaal_core::ApprovalStatus::Denied)
            .await;
        state
            .audit
            .record(kaal_security::audit::entry(
                "approval.tampered",
                approval.category,
                Some(approval.tool.clone()),
                "denied",
                Some(format!(
                    "approval_id={}; stored hash does not match expected={expected}",
                    approval.id
                )),
            ))
            .await;
        settle_linked_task_and_step(
            &state,
            &approval,
            kaal_core::StepStatus::Failed,
            kaal_core::TaskStatus::Failed,
            "stored approval action_hash does not match tool and arguments",
            now,
        )
        .await;
        return conflict_response(
            "approval_tampered",
            "stored approval action_hash does not match tool and arguments",
        );
    }

    if let Some(val) = body.get("actionHash")
        && !val.is_null()
    {
        let matches_expected = val.as_str().is_some_and(|provided| {
            kaal_security::constant_time_eq(provided.as_bytes(), expected.as_bytes())
        });
        if !matches_expected {
            state
                .audit
                .record(kaal_security::audit::entry(
                    "approval.hash_mismatch",
                    approval.category,
                    Some(approval.tool.clone()),
                    "rejected",
                    Some(format!(
                        "approval_id={}; client actionHash mismatch",
                        approval.id
                    )),
                ))
                .await;
            return conflict_response(
                "action_hash_mismatch",
                "provided actionHash does not match the pending action",
            );
        }
    }

    if status == kaal_core::ApprovalStatus::Denied {
        if let Err(error) = state
            .db
            .decide_approval(id, kaal_core::ApprovalStatus::Denied)
            .await
        {
            return ApiError(error).into_response();
        }
        state
            .audit
            .record(kaal_security::audit::entry(
                "approval.denied",
                approval.category,
                Some(approval.tool.clone()),
                "denied",
                Some(format!("action_hash={expected}")),
            ))
            .await;
        settle_linked_task_and_step(
            &state,
            &approval,
            kaal_core::StepStatus::Cancelled,
            kaal_core::TaskStatus::Cancelled,
            "user denied action",
            now,
        )
        .await;
        return Json(json!({ "status": status.as_str(), "executed": false })).into_response();
    }

    if let Some(task_id) = approval.task_id
        && let Ok(Some(task)) = state.db.get_task(task_id).await
        && task.status.is_terminal()
    {
        let _ = state
            .db
            .decide_approval(id, kaal_core::ApprovalStatus::Denied)
            .await;
        state
            .audit
            .record(kaal_security::audit::entry(
                "approval.task_terminal",
                approval.category,
                Some(approval.tool.clone()),
                "rejected",
                Some(format!(
                    "action_hash={expected}; linked task status={}",
                    task.status.as_str()
                )),
            ))
            .await;
        return conflict_response(
            "task_already_terminal",
            format!(
                "linked task is already {} and will not execute approved action",
                task.status.as_str()
            ),
        );
    }

    let verdict = state.policy.read().evaluate_tool(
        &approval.tool,
        approval.category,
        approval.risk,
        &approval.arguments,
    );
    if let kaal_security::Verdict::Deny { reason } = verdict {
        let _ = state
            .db
            .decide_approval(id, kaal_core::ApprovalStatus::Denied)
            .await;
        state
            .audit
            .record(kaal_security::audit::entry(
                "approval.policy_denied",
                approval.category,
                Some(approval.tool.clone()),
                "denied",
                Some(format!("action_hash={expected}; reason={reason}")),
            ))
            .await;
        settle_linked_task_and_step(
            &state,
            &approval,
            kaal_core::StepStatus::Failed,
            kaal_core::TaskStatus::Failed,
            &reason,
            now,
        )
        .await;
        return ApiError(KaalError::Blocked(reason)).into_response();
    }

    if approval.category == kaal_core::PermissionCategory::Shell {
        let cmd = approval
            .arguments
            .get("command")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if kaal_security::is_destructive_command(cmd) {
            let reason = "destructive shell command blocked by policy";
            let _ = state
                .db
                .decide_approval(id, kaal_core::ApprovalStatus::Denied)
                .await;
            state
                .audit
                .record(kaal_security::audit::entry(
                    "approval.blocked_destructive",
                    approval.category,
                    Some(approval.tool.clone()),
                    "denied",
                    Some(format!("action_hash={expected}")),
                ))
                .await;
            settle_linked_task_and_step(
                &state,
                &approval,
                kaal_core::StepStatus::Failed,
                kaal_core::TaskStatus::Failed,
                reason,
                now,
            )
            .await;
            return ApiError(KaalError::Blocked(reason.into())).into_response();
        }
    }

    if let Err(error) = state
        .db
        .decide_approval(id, kaal_core::ApprovalStatus::Approved)
        .await
    {
        return ApiError(error).into_response();
    }
    state
        .audit
        .record(kaal_security::audit::entry(
            "approval.approved",
            approval.category,
            Some(approval.tool.clone()),
            "approved",
            Some(format!("action_hash={expected}")),
        ))
        .await;

    let call = kaal_core::ToolCall {
        id: approval.id.as_uuid().to_string(),
        name: approval.tool.clone(),
        arguments: approval.arguments.clone(),
    };
    let result = state.tools.execute(&state.tool_ctx, &call).await;
    let output = kaal_core::text::redact_secrets(&result.content);
    let error = result.error.map(|e| kaal_core::text::redact_secrets(&e));

    state
        .audit
        .record(kaal_security::audit::entry(
            "tool.approved_exec",
            approval.category,
            Some(approval.tool.clone()),
            if result.ok { "ok" } else { "error" },
            Some(format!(
                "action_hash={expected}; {}",
                if result.ok {
                    output.as_str()
                } else {
                    error.as_deref().unwrap_or("")
                }
            )),
        ))
        .await;
    state
        .db
        .log_execution(
            "tool",
            "approval",
            &approval.tool,
            Some(if result.ok {
                output.as_str()
            } else {
                error.as_deref().unwrap_or("")
            }),
            approval.task_id,
            result.ok,
        )
        .await
        .ok();

    if let Some(task_id) = approval.task_id {
        if let Some(step_id) = approval.step_id
            && let Ok(steps) = state.db.list_steps(task_id).await
            && let Some(mut step) = steps.into_iter().find(|s| s.id == step_id)
        {
            if result.ok {
                step.status = kaal_core::StepStatus::Succeeded;
                step.result = Some(output.clone());
                step.verification =
                    Some("executed after explicit user approval; tool returned ok".into());
            } else {
                step.status = kaal_core::StepStatus::Failed;
                step.error = error.clone();
            }
            step.finished_at = Some(now);
            let _ = state.db.update_step(&step).await;
        }
        if let Ok(Some(mut task)) = state.db.get_task(task_id).await
            && !task.status.is_terminal()
        {
            if result.ok {
                task.status = kaal_core::TaskStatus::Completed;
                task.result = Some(output.clone());
                task.summary = Some(format!(
                    "approved `{}` executed; verify external side effects if applicable",
                    approval.tool
                ));
                task.completed_steps = task.completed_steps.saturating_add(1);
            } else {
                task.status = kaal_core::TaskStatus::Failed;
                task.error = error.clone();
            }
            task.completed_at = Some(now);
            task.updated_at = now;
            if state.db.update_task(&task).await.is_ok() {
                let _ = state
                    .events
                    .send(kaal_core::KaalEvent::TaskUpdated { task });
            }
        }
    }

    Json(json!({
        "status": status.as_str(),
        "executed": true,
        "ok": result.ok,
        "output": output,
        "error": error,
    }))
    .into_response()
}

// ---------------------------------------------------------------------------
// System 1 routing, live steering, and controlled browser
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct System1RouteBody {
    input: String,
}

async fn system1_route(Json(body): Json<System1RouteBody>) -> ApiResult {
    match kaal_agent::system1::route_command(&body.input) {
        kaal_agent::system1::RouteDecision::Fast {
            intent,
            confidence,
            reason,
        } => Ok(Json(json!({
            "decision": "fast",
            "intent": intent,
            "confidence": confidence,
            "reason": reason,
        }))),
        kaal_agent::system1::RouteDecision::Escalate { reason } => Ok(Json(json!({
            "decision": "escalate",
            "intent": Value::Null,
            "confidence": Value::Null,
            "reason": reason,
        }))),
    }
}

#[derive(Deserialize)]
struct SteerBody {
    note: String,
}

async fn agent_steer(State(state): State<Arc<AppState>>, Json(body): Json<SteerBody>) -> ApiResult {
    let note = body.note.trim();
    if note.is_empty() {
        return Err(KaalError::InvalidInput("steering note cannot be empty".into()).into());
    }
    state.steering.push_steering(note);
    state
        .audit
        .record(kaal_security::audit::entry(
            "agent.steer",
            kaal_core::PermissionCategory::Admin,
            None,
            "queued",
            Some(format!("len={}", note.len())),
        ))
        .await;
    Ok(Json(json!({ "queued": true })))
}

async fn agent_pause(State(state): State<Arc<AppState>>) -> ApiResult {
    state.steering.pause();
    let takeover = state.steering.takeover_requested();
    state
        .audit
        .record(kaal_security::audit::entry(
            "agent.pause",
            kaal_core::PermissionCategory::Admin,
            None,
            "paused",
            None,
        ))
        .await;
    Ok(Json(json!({ "paused": true, "takeover": takeover })))
}

async fn agent_resume(State(state): State<Arc<AppState>>) -> ApiResult {
    state.steering.clear_takeover();
    state.steering.resume();
    state
        .audit
        .record(kaal_security::audit::entry(
            "agent.resume",
            kaal_core::PermissionCategory::Admin,
            None,
            "resumed",
            None,
        ))
        .await;
    Ok(Json(json!({ "paused": false, "takeover": false })))
}

async fn agent_takeover(State(state): State<Arc<AppState>>) -> ApiResult {
    state.steering.request_takeover();
    state.steering.pause();
    state
        .audit
        .record(kaal_security::audit::entry(
            "agent.takeover",
            kaal_core::PermissionCategory::Admin,
            None,
            "takeover",
            None,
        ))
        .await;
    Ok(Json(json!({ "paused": true, "takeover": true })))
}

async fn agent_status(State(state): State<Arc<AppState>>) -> ApiResult {
    Ok(Json(json!({
        "paused": state.steering.is_paused(),
        "takeover": state.steering.takeover_requested(),
        "activeRuns": state.active_run_count(),
    })))
}

async fn browser_status(State(state): State<Arc<AppState>>) -> ApiResult {
    let chrome_path = kaal_browser::find_chrome();
    let debug_port = *state.browser_debug_port.read();
    Ok(Json(json!({
        "chromePath": chrome_path.as_ref().map(|p| p.display().to_string()),
        "chromeFound": chrome_path.is_some(),
        "active": debug_port.is_some(),
        "debugPort": debug_port,
    })))
}

#[derive(Deserialize)]
struct BrowserOpenBody {
    url: String,
}

async fn browser_open(
    State(state): State<Arc<AppState>>,
    Json(body): Json<BrowserOpenBody>,
) -> ApiResult {
    let url = body.url.trim();
    kaal_browser::validate_url(url)?;
    let verdict = state.policy.read().evaluate_tool(
        "browser.open",
        kaal_core::PermissionCategory::Browser,
        kaal_core::RiskLevel::High,
        &json!({ "url": url }),
    );
    match verdict {
        kaal_security::Verdict::Allow { .. } => {}
        kaal_security::Verdict::Ask { reason, .. } | kaal_security::Verdict::Deny { reason } => {
            return Err(KaalError::PermissionDenied(format!(
                "browser navigation requires approval or is denied: {reason}"
            ))
            .into());
        }
    }
    let session = state.browser.session().await?;
    *state.browser_debug_port.write() = Some(session.config.debug_port);
    let page = session.navigate(url).await?;
    let snapshot =
        kaal_browser::fence_page_snapshot(&page.url, &format!("{}\n\n{}", page.title, page.text));
    let consequential = kaal_browser::is_consequential_action("navigate", &page.title)
        || kaal_browser::is_consequential_action("navigate", &page.url);
    Ok(Json(json!({
        "title": page.title,
        "url": page.url,
        "snapshot": snapshot,
        "consequential": consequential,
    })))
}

async fn browser_close(State(state): State<Arc<AppState>>) -> ApiResult {
    state.browser.close().await;
    *state.browser_debug_port.write() = None;
    Ok(Json(json!({ "closed": true })))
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
