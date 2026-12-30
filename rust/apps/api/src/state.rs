//! Application state: every privileged capability lives here and is reachable
//! only through the HTTP surface in `routes`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use kaal_agent::{AgentConfig, EventSink};
use kaal_ai::{ChatProvider, ProviderRegistry, catalog};
use kaal_automation::{AutomationEngine, AutomationStore, Scheduler};
use kaal_browser::{BrowserConfig, BrowserService};
use kaal_computer::{ComputerBackend, ComputerService, OcrEngine, UnavailableOcr, computer_tools};
use kaal_core::{
    AppSettings, AutomationJob, AutomationRun, KaalError, KaalEvent, ModelInfo, ProviderConfig,
    ProviderId, Result,
};
use kaal_integrations::integration_tools;
use kaal_mcp::{McpClient, McpServerConfig as McpClientConfig, McpTool};
use kaal_memory::MemoryStore;
use kaal_model_router::{Candidate, Router, RouterConfig, TaskKind, TaskProfile};
use kaal_security::{
    PermissionPolicy, SharedCredentialStore,
    audit::{FileAuditLog, SharedAuditLog},
    credentials::default_store,
};
use kaal_storage::Database;
use kaal_tools::{ToolContext, ToolRegistry, builtin::MemoryClipboard};
use parking_lot::RwLock;
use serde::Serialize;
use serde_json::json;
use tokio::sync::broadcast;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Resolved provider/model pair used for one request.
pub struct ResolvedModel {
    pub provider: ProviderConfig,
    pub model_id: String,
    pub model: Option<ModelInfo>,
    pub reason: String,
}

/// Answers Live Talk transcripts with the same memory-aware pipeline as chat.
pub struct ChatResponder {
    pub state: Arc<AppState>,
}

#[async_trait]
impl kaal_realtime::Responder for ChatResponder {
    async fn respond(&self, transcript: &str) -> Result<String> {
        let resolved = self.state.resolve_model(None).await?;
        let provider = self.state.provider(&resolved.provider)?;
        let context = self
            .state
            .memory
            .context_block(transcript, 800)
            .await
            .unwrap_or_default();
        let system = format!(
            "You are KAAL, a concise voice assistant. Answer in at most three short sentences. {context}"
        );
        let request = kaal_ai::ChatRequest::new(resolved.model_id)
            .system(system)
            .message(kaal_ai::WireMessage::text(
                kaal_core::Role::User,
                transcript,
            ));
        let outcome = provider.complete(request).await?;
        Ok(outcome.content)
    }
}

/// Sync applies into local storage: memories and settings are supported, other
/// entities report an explicit failure instead of silently discarding data.
pub struct DbLocalState {
    pub db: Arc<Database>,
    pub memory: Arc<MemoryStore>,
}

#[async_trait]
impl kaal_sync::LocalState for DbLocalState {
    async fn local_revision(&self, entity: kaal_core::SyncEntity, id: &str) -> Result<Option<i64>> {
        Ok(self
            .db
            .get_setting(&format!("sync.rev.{}.{id}", entity.as_str()))
            .await?
            .and_then(|value| value.as_i64()))
    }

    async fn apply(&self, record: &kaal_sync::RemoteRecord) -> Result<()> {
        match record.entity {
            kaal_core::SyncEntity::Memory => {
                let content = record
                    .payload
                    .get("content")
                    .or_else(|| record.payload.get("text"))
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        KaalError::InvalidInput("memory record has no content".into())
                    })?;
                self.memory
                    .remember(kaal_core::MemoryKind::Semantic, content, vec![], 0.6, None)
                    .await?;
            }
            kaal_core::SyncEntity::Setting => {
                self.db
                    .set_setting(&record.entity_id, record.payload.clone())
                    .await?;
            }
            other => {
                return Err(KaalError::Unsupported(format!(
                    "sync apply for `{}` is not implemented yet",
                    other.as_str()
                )));
            }
        }
        self.db
            .set_setting(
                &format!("sync.rev.{}.{}", record.entity.as_str(), record.entity_id),
                json!(record.revision),
            )
            .await?;
        Ok(())
    }

    async fn save_conflict_copy(
        &self,
        record: &kaal_sync::RemoteRecord,
        suffix: &str,
    ) -> Result<()> {
        self.db
            .set_setting(
                &format!(
                    "sync.conflict.{}.{}.{}",
                    record.entity.as_str(),
                    record.entity_id,
                    suffix
                ),
                json!({
                    "revision": record.revision,
                    "payload": record.payload,
                    "updatedAt": record.updated_at,
                }),
            )
            .await
    }
}

pub struct AppState {
    pub data_dir: PathBuf,
    pub db: Arc<Database>,
    pub vault: SharedCredentialStore,
    pub http: Arc<dyn kaal_core::HttpTransport>,
    pub settings: RwLock<AppSettings>,
    pub policy: Arc<RwLock<PermissionPolicy>>,
    pub audit: SharedAuditLog,
    pub memory: Arc<MemoryStore>,
    pub tools: Arc<ToolRegistry>,
    pub tool_ctx: Arc<ToolContext>,
    pub ai: ProviderRegistry,
    pub router: Router,
    pub computer: Arc<ComputerService>,
    pub browser: Arc<BrowserService>,
    pub automation: Arc<AutomationEngine>,
    pub scheduler: Arc<Scheduler>,
    pub sync: Arc<kaal_sync::SyncEngine>,
    pub mcp: RwLock<HashMap<String, Arc<McpClient>>>,
    /// In-flight OAuth authorizations (single use, ten minute lifetime).
    pub oauth: crate::oauth::OAuthBroker,
    /// Native Google sign-in flows (loopback callback, PKCE, system browser).
    pub google: crate::google_oauth::GoogleFlows,
    /// Live task cancellation tokens keyed by TaskId.
    pub active_runs: RwLock<HashMap<kaal_core::TaskId, tokio_util::sync::CancellationToken>>,
    /// Live mid-task steering, pause/resume, and takeover controller shared with agent runs.
    pub steering: kaal_agent::steering::SteeringController,
    /// Debug port of the active browser session opened via the HTTP API, if any.
    pub browser_debug_port: RwLock<Option<u16>>,
    /// Parent cancellation token for all in-flight runs; rotated on emergency stop.
    stop_token: RwLock<tokio_util::sync::CancellationToken>,
    /// Serializes approval decisions so an approved action can execute at most once.
    pub approval_lock: tokio::sync::Mutex<()>,
    pub events: broadcast::Sender<KaalEvent>,
    pub token: String,
}

impl AppState {
    pub async fn bootstrap(data_dir: PathBuf, token: String) -> Result<Arc<Self>> {
        let http: Arc<dyn kaal_core::HttpTransport> =
            Arc::new(kaal_core::http::ReqwestTransport::new());
        Self::bootstrap_with_transport(data_dir, token, http).await
    }

    /// Bootstrap with an explicit HTTP transport. Tests use this so no call
    /// leaves the machine; production always uses `bootstrap`.
    pub async fn bootstrap_with_transport(
        data_dir: PathBuf,
        token: String,
        http: Arc<dyn kaal_core::HttpTransport>,
    ) -> Result<Arc<Self>> {
        let config_dir = data_dir.join("config");
        let vault = default_store(&config_dir)?;
        Self::bootstrap_with_services(data_dir, token, http, vault).await
    }

    /// Bootstrap with an explicit transport and credential store.
    ///
    /// Tests pass a per-test store: the OS vault is a machine-wide namespace, so
    /// tests must not write the keys a real installation uses.
    pub async fn bootstrap_with_services(
        data_dir: PathBuf,
        token: String,
        http: Arc<dyn kaal_core::HttpTransport>,
        vault: SharedCredentialStore,
    ) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&data_dir)?;
        let config_dir = data_dir.join("config");
        std::fs::create_dir_all(&config_dir)?;

        let db = Arc::new(Database::open(data_dir.join("kaal.db")).await?);
        db.migrate().await?;

        let settings = db.load_settings().await.unwrap_or_default();
        let policy = Arc::new(RwLock::new(PermissionPolicy::default_for(
            settings.autonomy_level,
        )));
        let audit: SharedAuditLog = Arc::new(FileAuditLog::new(&data_dir.join("audit"))?);
        let memory = Arc::new(MemoryStore::new(db.clone()));

        let clipboard = Arc::new(MemoryClipboard::default());
        let workspace = dirs_workspace();
        let tool_ctx = Arc::new(ToolContext::new(
            workspace.clone(),
            data_dir.clone(),
            http.clone(),
            memory.clone(),
            clipboard,
        ));

        let tools = Arc::new(ToolRegistry::default());
        tools.register_all(kaal_tools::builtin::builtin_tools());

        let backend: Arc<dyn ComputerBackend> = default_backend();
        let computer = Arc::new(ComputerService::new(
            backend,
            Arc::new(UnavailableOcr) as Arc<dyn OcrEngine>,
            policy.clone(),
            audit.clone(),
        ));
        tools.register_all(computer_tools(computer.clone()));

        let browser = BrowserService::new(
            BrowserConfig::new(data_dir.join("browser-profile")),
            http.clone(),
        );
        tools.register_all(kaal_browser::browser_tools(browser.clone()));

        let integrations = db.list_integrations().await.unwrap_or_default();
        for config in integrations.iter().filter(|c| c.enabled && c.connected) {
            if let Ok(connector) = build_connector(config, vault.clone(), http.clone()) {
                for tool in integration_tools(&[connector]) {
                    tools.register(tool);
                }
            }
        }

        let ai = ProviderRegistry::new(http.clone(), vault.clone());
        let automation_store: Arc<dyn AutomationStore> =
            Arc::new(DbAutomationStore { db: db.clone() });
        let automation = AutomationEngine::new(tools.clone(), tool_ctx.clone(), automation_store);
        let scheduler = Scheduler::new(automation.clone());
        let sync = kaal_sync::SyncEngine::new(
            Arc::new(kaal_sync::FolderSyncProvider::new(data_dir.join("sync"))),
            Arc::new(DbLocalState {
                db: db.clone(),
                memory: memory.clone(),
            }),
            hostname(),
        );
        let (events, _) = broadcast::channel(256);

        let state = Arc::new(Self {
            data_dir,
            db,
            vault,
            http,
            settings: RwLock::new(settings),
            policy,
            audit,
            memory,
            tools,
            tool_ctx,
            ai,
            router: Router::new(),
            computer,
            browser,
            automation,
            scheduler,
            sync,
            mcp: RwLock::new(HashMap::new()),
            oauth: crate::oauth::OAuthBroker::new(),
            google: crate::google_oauth::GoogleFlows::new(),
            active_runs: RwLock::new(HashMap::new()),
            steering: kaal_agent::steering::SteeringController::new(),
            browser_debug_port: RwLock::new(None),
            stop_token: RwLock::new(tokio_util::sync::CancellationToken::new()),
            approval_lock: tokio::sync::Mutex::new(()),
            events,
            token,
        });

        state.recover_unfinished_tasks().await;
        state.start_mcp_servers().await;
        state.scheduler.start(std::time::Duration::from_secs(20));
        Ok(state)
    }

    /// Mark orphaned unfinished tasks from a previous crash/shutdown as failed
    /// without silently re-executing them. `AwaitingApproval` tasks stay intact
    /// so pending user approvals remain reviewable.
    async fn recover_unfinished_tasks(&self) {
        let unfinished = match self.db.unfinished_tasks().await {
            Ok(tasks) => tasks,
            Err(error) => {
                tracing::warn!(%error, "failed to load unfinished tasks during recovery");
                return;
            }
        };
        for mut task in unfinished {
            if !matches!(
                task.status,
                kaal_core::TaskStatus::Pending
                    | kaal_core::TaskStatus::Planning
                    | kaal_core::TaskStatus::Running
                    | kaal_core::TaskStatus::Verifying
            ) {
                continue;
            }
            let previous = task.status.as_str();
            let now = Utc::now();
            task.status = kaal_core::TaskStatus::Failed;
            task.error =
                Some("interrupted by previous shutdown or crash; review before retrying".into());
            task.completed_at = Some(now);
            task.updated_at = now;
            if let Err(error) = self.db.update_task(&task).await {
                tracing::warn!(task = %task.id, %error, "failed to recover interrupted task");
                continue;
            }
            self.audit
                .record(kaal_security::audit::entry(
                    "task.recovered_failed",
                    kaal_core::PermissionCategory::Admin,
                    Some(task.id.as_uuid().to_string()),
                    "interrupted",
                    Some(format!("previous_status={previous}; not re-executed")),
                ))
                .await;
        }
    }

    /// Allocate a child cancellation token tied to the current emergency-stop generation.
    pub fn child_run_token(&self) -> tokio_util::sync::CancellationToken {
        self.stop_token.read().child_token()
    }

    /// Register a live task run so individual cancel and emergency stop reach it.
    pub fn register_run(&self, id: kaal_core::TaskId, token: tokio_util::sync::CancellationToken) {
        self.active_runs.write().insert(id, token);
    }

    /// Remove a finished task run from the active registry.
    pub fn unregister_run(&self, id: kaal_core::TaskId) {
        self.active_runs.write().remove(&id);
    }

    /// Cancel a single registered task run, returning true if a live token was cancelled.
    pub fn cancel_run(&self, id: kaal_core::TaskId) -> bool {
        if let Some(token) = self.active_runs.write().remove(&id) {
            token.cancel();
            true
        } else {
            false
        }
    }

    /// Cancel all active runs and rotate the global stop token so future runs can proceed.
    pub fn cancel_all_runs(&self) -> usize {
        let prev_stop = std::mem::replace(
            &mut *self.stop_token.write(),
            tokio_util::sync::CancellationToken::new(),
        );
        prev_stop.cancel();
        let runs: Vec<tokio_util::sync::CancellationToken> = self
            .active_runs
            .write()
            .drain()
            .map(|(_, token)| token)
            .collect();
        let count = runs.len();
        for token in runs {
            token.cancel();
        }
        count
    }

    /// Number of currently registered live agent runs.
    pub fn active_run_count(&self) -> usize {
        self.active_runs.read().len()
    }

    /// Start every enabled, trusted MCP server and expose its tools.
    pub async fn start_mcp_servers(&self) {
        let servers = self.db.list_mcp_servers().await.unwrap_or_default();
        for server in servers.into_iter().filter(|s| s.enabled) {
            match self.start_mcp_server(&server).await {
                Ok(tools) => tracing::info!(server = %server.name, tools, "MCP server ready"),
                Err(error) => tracing::warn!(server = %server.name, %error, "MCP server failed"),
            }
        }
    }

    pub async fn start_mcp_server(&self, server: &kaal_core::McpServerConfig) -> Result<usize> {
        let transport = match server.transport {
            kaal_core::McpTransport::Stdio => kaal_mcp::McpTransportConfig::Stdio {
                command: server.command.clone().unwrap_or_default(),
                args: server.args.clone(),
                env: server.env.clone(),
            },
            kaal_core::McpTransport::Http => kaal_mcp::McpTransportConfig::Http {
                url: server.url.clone().unwrap_or_default(),
                headers: Default::default(),
            },
        };
        let auth_header = if server.transport == kaal_core::McpTransport::Http {
            match server.credential_key.as_deref() {
                Some(key) => self
                    .vault
                    .get(key)?
                    .filter(|secret| !secret.expose().trim().is_empty())
                    .map(|secret| {
                        kaal_security::SecretString::new(format!(
                            "Bearer {}",
                            secret.expose().trim()
                        ))
                    }),
                None => None,
            }
        } else {
            None
        };
        let config = McpClientConfig {
            id: server.id.as_uuid().to_string(),
            name: server.name.clone(),
            transport,
            enabled: server.enabled,
            trusted: server.trusted,
        };
        let client = McpClient::with_auth_header(config, self.http.clone(), auth_header);
        client.initialize().await?;
        let tools = client.list_tools().await?;
        for tool in &tools {
            self.tools.register(Arc::new(McpTool {
                server_id: server.id.as_uuid().to_string(),
                server_name: server.name.clone(),
                tool: tool.clone(),
                client: client.clone(),
                trusted: server.trusted,
            }));
        }
        self.mcp
            .write()
            .insert(server.id.as_uuid().to_string(), client);
        Ok(tools.len())
    }

    /// Stopping a server also drops its tools: a stopped server must not keep
    /// advertising callable schemas to the agent.
    pub async fn stop_mcp_server(&self, id: &str) {
        let client = self.mcp.write().remove(id);
        if let Some(client) = client {
            let removed = self
                .tools
                .unregister_prefix(&kaal_mcp::tool_prefix(&client.config.name));
            client.shutdown().await;
            tracing::info!(server = %client.config.name, tools = removed, "MCP server stopped");
        }
    }

    /// Stop every running MCP server and remove its tools from the registry.
    pub async fn stop_all_mcp_servers(&self) -> usize {
        let clients: Vec<Arc<McpClient>> = self.mcp.write().drain().map(|(_, c)| c).collect();
        let count = clients.len();
        for client in clients {
            self.tools
                .unregister_prefix(&kaal_mcp::tool_prefix(&client.config.name));
            client.shutdown().await;
            tracing::info!(server = %client.config.name, "MCP server stopped");
        }
        count
    }

    /// Gracefully stop background services (active runs, scheduler, MCP stdio
    /// child processes, and any managed browser process) when the shell exits.
    pub async fn shutdown(&self) {
        self.cancel_all_runs();
        self.steering.resume();
        self.scheduler.stop();
        self.stop_all_mcp_servers().await;
        self.browser.close().await;
        *self.browser_debug_port.write() = None;
    }

    /// Build a provider client, surfacing a clear error when the key is missing.
    pub fn provider(&self, config: &ProviderConfig) -> Result<Arc<dyn ChatProvider>> {
        self.ai.build(config)
    }

    pub async fn resolve_model(&self, requested: Option<&str>) -> Result<ResolvedModel> {
        let providers = self.db.list_providers().await?;
        let enabled: Vec<ProviderConfig> = providers.into_iter().filter(|p| p.enabled).collect();
        if enabled.is_empty() {
            return Err(KaalError::Config(
                "no AI provider configured. Add one in Settings → Providers.".into(),
            ));
        }
        let mut candidates = Vec::new();
        for provider in &enabled {
            for model in self.db.models_for_provider(provider.id).await? {
                if model.enabled {
                    candidates.push(Candidate {
                        provider_id: provider.id,
                        provider_kind: provider.kind,
                        model,
                        healthy: true,
                    });
                }
            }
        }
        if candidates.is_empty() {
            return Err(KaalError::Config(
                "the configured providers have no models. Re-add the provider or run model discovery."
                    .into(),
            ));
        }

        if let Some(requested) = requested.map(str::trim).filter(|m| !m.is_empty()) {
            if let Some(candidate) = candidates
                .iter()
                .find(|c| c.model.model_id == requested)
                .or_else(|| {
                    candidates
                        .iter()
                        .find(|c| c.model.model_id.rsplit('/').next() == Some(requested))
                })
            {
                let provider = enabled
                    .iter()
                    .find(|p| p.id == candidate.provider_id)
                    .expect("candidate provider exists");
                return Ok(ResolvedModel {
                    provider: provider.clone(),
                    model_id: candidate.model.model_id.clone(),
                    model: Some(candidate.model.clone()),
                    reason: "user selection".into(),
                });
            }
        }

        let settings = self.settings.read().clone();
        if settings.routing_mode == kaal_core::RoutingMode::Manual {
            if let Some(default_model) = settings.default_model.clone() {
                if let Some(candidate) = candidates
                    .iter()
                    .find(|c| c.model.model_id == default_model)
                {
                    let provider = enabled
                        .iter()
                        .find(|p| p.id == candidate.provider_id)
                        .expect("candidate provider exists");
                    return Ok(ResolvedModel {
                        provider: provider.clone(),
                        model_id: candidate.model.model_id.clone(),
                        model: Some(candidate.model.clone()),
                        reason: "default model".into(),
                    });
                }
            }
        }

        let profile = TaskProfile::new(TaskKind::Chat, 1_000);
        let config = RouterConfig {
            mode: settings.routing_mode,
            daily_budget_usd: settings.daily_budget_usd,
            spent_today_usd: 0.0,
            max_context_tokens: settings.max_context_tokens,
        };
        let selection = self.router.select(&candidates, &profile, &config)?;
        let provider = enabled
            .iter()
            .find(|p| p.id == selection.provider_id)
            .expect("selected provider exists");
        let model = candidates
            .iter()
            .find(|c| {
                c.provider_id == selection.provider_id && c.model.model_id == selection.model_id
            })
            .map(|c| c.model.clone());
        Ok(ResolvedModel {
            provider: provider.clone(),
            model_id: selection.model_id,
            model,
            reason: selection.reason,
        })
    }

    /// Expose a verified connector's actions to the agent.
    pub fn register_integration_tools(&self, connector: &Arc<dyn kaal_integrations::Connector>) {
        let prefix = format!("integration.{}.", connector.kind().as_str());
        self.tools.unregister_prefix(&prefix);
        for tool in integration_tools(std::slice::from_ref(connector)) {
            self.tools.register(tool);
        }
    }

    /// Stop exposing a connector's actions, e.g. after a disconnect or delete.
    pub fn unregister_integration_tools(&self, kind: kaal_core::IntegrationKind) {
        self.tools
            .unregister_prefix(&format!("integration.{}.", kind.as_str()));
    }

    pub fn agent_config(&self) -> AgentConfig {
        AgentConfig::default()
    }

    pub fn emit(&self, event: KaalEvent) {
        let _ = self.events.send(event);
    }
}

/// Event sink that forwards core events to the broadcast channel.
pub struct BroadcastSink {
    pub sender: broadcast::Sender<KaalEvent>,
}

impl EventSink for BroadcastSink {
    fn emit(&self, event: KaalEvent) {
        let _ = self.sender.send(event);
    }
}

/// Automation persistence on top of the SQLite schema.
pub struct DbAutomationStore {
    db: Arc<Database>,
}

#[async_trait]
impl AutomationStore for DbAutomationStore {
    async fn jobs(&self) -> Result<Vec<AutomationJob>> {
        self.db.list_automations().await
    }

    async fn save_job(&self, job: &AutomationJob) -> Result<()> {
        self.db.upsert_automation(job).await?;
        self.db.record_automation_run(job).await
    }

    async fn delete_job(&self, id: &str) -> Result<()> {
        let id: kaal_core::AutomationId = id
            .parse()
            .map_err(|_| KaalError::InvalidInput("invalid automation id".into()))?;
        self.db.delete_automation(id).await
    }

    async fn record_run(&self, run: &AutomationRun) -> Result<()> {
        self.db.insert_automation_run(run).await
    }

    async fn runs(&self, job_id: &str, limit: usize) -> Result<Vec<AutomationRun>> {
        let id: kaal_core::AutomationId = job_id
            .parse()
            .map_err(|_| KaalError::InvalidInput("invalid automation id".into()))?;
        self.db.automation_runs(Some(id), limit as i64).await
    }
}

pub fn build_connector(
    config: &kaal_core::IntegrationConfig,
    vault: SharedCredentialStore,
    http: Arc<dyn kaal_core::HttpTransport>,
) -> Result<Arc<dyn kaal_integrations::Connector>> {
    let mapped = kaal_integrations::IntegrationConfig {
        id: config.id.as_uuid().to_string(),
        kind: map_kind(config.kind),
        name: config.display_name.clone(),
        settings: config.settings.clone(),
        credential_key: config.credential_key.clone(),
        enabled: config.enabled,
    };
    kaal_integrations::build(&mapped, vault, http)
}

pub fn map_kind(kind: kaal_core::IntegrationKind) -> kaal_integrations::IntegrationKind {
    use kaal_core::IntegrationKind as Core;
    use kaal_integrations::IntegrationKind as Connector;
    match kind {
        Core::WhatsApp => Connector::WhatsApp,
        Core::GoogleDrive => Connector::GoogleDrive,
        Core::GoogleCalendar => Connector::GoogleCalendar,
        Core::Gmail => Connector::Gmail,
        Core::GitHub => Connector::GitHub,
        Core::MongoDb => Connector::MongoDb,
        Core::PostgreSql => Connector::PostgreSql,
        Core::OneDrive => Connector::OneDrive,
        Core::Dropbox => Connector::Dropbox,
        Core::GoogleSheets => Connector::GoogleSheets,
        Core::RestApi => Connector::RestApi,
    }
}

/// Platform backend: real Win32 on Windows, a clear error elsewhere.
fn default_backend() -> Arc<dyn ComputerBackend> {
    #[cfg(windows)]
    {
        Arc::new(kaal_computer::windows::WindowsBackend::new())
    }
    #[cfg(not(windows))]
    {
        Arc::new(kaal_computer::UnsupportedBackend {
            platform: std::env::consts::OS,
        })
    }
}

pub fn hostname() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "kaal-device".into())
}

pub fn dirs_workspace() -> PathBuf {
    if let Ok(path) = std::env::var("KAAL_WORKSPACE") {
        return PathBuf::from(path);
    }
    #[cfg(windows)]
    {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            return PathBuf::from(profile);
        }
    }
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

pub fn default_data_dir() -> PathBuf {
    if let Ok(path) = std::env::var("KAAL_DATA_DIR") {
        return PathBuf::from(path);
    }
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("KAAL");
        }
    }
    std::env::var("HOME")
        .map(|home| PathBuf::from(home).join(".local/share/kaal"))
        .unwrap_or_else(|_| PathBuf::from("./kaal-data"))
}

/// Default model rows for a freshly added provider.
pub async fn seed_provider_models(db: &Database, provider: &ProviderConfig) -> Result<usize> {
    let models = catalog::seed_models(provider.id, provider.kind);
    let count = models.len();
    for model in models {
        db.upsert_model(&model).await?;
    }
    Ok(count)
}

pub fn provider_summary(provider: &ProviderConfig, models: &[ModelInfo]) -> serde_json::Value {
    json!({
        "id": provider.id.as_uuid().to_string(),
        "kind": provider.kind.as_str(),
        "name": provider.name,
        "baseUrl": provider.base_url,
        "enabled": provider.enabled,
        "hasKey": provider
            .credential_key
            .as_deref()
            .map(key_is_present)
            .unwrap_or(false),
        "models": models
            .iter()
            .map(|m| json!({
                "id": m.model_id,
                "displayName": m.display_name,
                "contextWindow": m.context_window,
                "vision": m.capabilities.vision,
                "tools": m.capabilities.tools,
                "coding": m.coding_score,
                "reasoning": m.reasoning_score,
                "enabled": m.enabled,
            }))
            .collect::<Vec<_>>(),
    })
}

fn key_is_present(_key: &str) -> bool {
    // Presence is tracked in the providers table via `credential_key`; the
    // secret itself is never read into the UI.
    true
}

pub fn now_iso() -> String {
    Utc::now().to_rfc3339()
}

/// Serialisable runtime snapshot for the dashboard.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSnapshot {
    pub version: String,
    pub platform: String,
    pub data_dir: String,
    pub conversations: i64,
    pub memories: i64,
    pub tools: usize,
    pub providers: usize,
    pub automations: usize,
    pub mcp_servers: usize,
    pub integrations: usize,
    pub scheduler_running: bool,
    pub startup_supported: bool,
    pub vault: &'static str,
}

pub async fn snapshot(state: &AppState) -> Result<RuntimeSnapshot> {
    let memories = state
        .db
        .memory_counts()
        .await?
        .into_iter()
        .map(|(_, count)| count)
        .sum();
    let mcp_servers = state.mcp.read().len();
    Ok(RuntimeSnapshot {
        version: VERSION.to_string(),
        platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        data_dir: state.data_dir.display().to_string(),
        conversations: state.db.count_conversations().await?,
        memories,
        tools: state.tools.specs().len(),
        providers: state.db.list_providers().await?.len(),
        automations: state.db.list_automations().await?.len(),
        mcp_servers,
        integrations: state.db.list_integrations().await?.len(),
        scheduler_running: state.scheduler.is_running(),
        startup_supported: crate::startup::supported(),
        vault: if cfg!(windows) {
            "Windows Credential Manager"
        } else {
            "encrypted local vault"
        },
    })
}

/// Provider id parsing shared by routes.
pub fn parse_provider_id(value: &str) -> Result<ProviderId> {
    value
        .parse()
        .map_err(|_| KaalError::InvalidInput("invalid provider id".into()))
}
