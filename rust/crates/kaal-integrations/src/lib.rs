//! External integrations.
//!
//! Each connector speaks an official API, resolves its credentials from the
//! vault at call time, and exposes typed actions that become agent tools.
//! Connections are only reported healthy after a real API call succeeds.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use base64::Engine;
use kaal_core::{
    HttpRequest, HttpTransport, KaalError, Result, RiskLevel, ToolCall, ToolCategory, ToolSource,
    ToolSpec,
};
use kaal_security::{SecretString, SharedCredentialStore};
use kaal_tools::{Tool, ToolContext, ToolOutcome};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub mod github;
pub mod google;
pub mod oauth;
pub mod storage_cloud;
pub mod whatsapp;

pub use github::GitHubConnector;
pub use google::GoogleConnector;
pub use storage_cloud::{DropboxConnector, OneDriveConnector};
pub use whatsapp::WhatsAppConnector;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationKind {
    GitHub,
    Gmail,
    GoogleCalendar,
    GoogleDrive,
    GoogleSheets,
    WhatsApp,
    OneDrive,
    Dropbox,
    PostgreSql,
    MongoDb,
    RestApi,
}

impl IntegrationKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            IntegrationKind::GitHub => "github",
            IntegrationKind::Gmail => "gmail",
            IntegrationKind::GoogleCalendar => "google_calendar",
            IntegrationKind::GoogleDrive => "google_drive",
            IntegrationKind::GoogleSheets => "google_sheets",
            IntegrationKind::WhatsApp => "whatsapp",
            IntegrationKind::OneDrive => "onedrive",
            IntegrationKind::Dropbox => "dropbox",
            IntegrationKind::PostgreSql => "postgresql",
            IntegrationKind::MongoDb => "mongodb",
            IntegrationKind::RestApi => "rest_api",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "github" => IntegrationKind::GitHub,
            "gmail" => IntegrationKind::Gmail,
            "google_calendar" => IntegrationKind::GoogleCalendar,
            "google_drive" => IntegrationKind::GoogleDrive,
            "google_sheets" => IntegrationKind::GoogleSheets,
            "whatsapp" => IntegrationKind::WhatsApp,
            "onedrive" => IntegrationKind::OneDrive,
            "dropbox" => IntegrationKind::Dropbox,
            "postgresql" => IntegrationKind::PostgreSql,
            "mongodb" => IntegrationKind::MongoDb,
            "rest_api" => IntegrationKind::RestApi,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationConfig {
    pub id: String,
    pub kind: IntegrationKind,
    pub name: String,
    pub enabled: bool,
    /// Non-secret settings (URLs, account ids, scopes).
    #[serde(default)]
    pub settings: BTreeMap<String, String>,
    /// Vault key holding the secret (token, connection string).
    pub credential_key: Option<String>,
}

impl IntegrationConfig {
    pub fn new(kind: IntegrationKind, name: impl Into<String>) -> Self {
        let id = uuid::Uuid::new_v4().to_string();
        Self {
            credential_key: Some(format!("integration.{}.{}", kind.as_str(), id)),
            id,
            kind,
            name: name.into(),
            enabled: true,
            settings: BTreeMap::new(),
        }
    }

    pub fn setting(&self, key: &str) -> Option<&str> {
        self.settings.get(key).map(String::as_str)
    }

    pub fn require_setting(&self, key: &str) -> Result<String> {
        self.setting(key).map(str::to_string).ok_or_else(|| {
            KaalError::Config(format!(
                "{} integration is missing `{key}` in its settings",
                self.name
            ))
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: Value,
    pub write: bool,
}

#[async_trait]
pub trait Connector: Send + Sync {
    fn kind(&self) -> IntegrationKind;
    fn name(&self) -> &str;
    fn actions(&self) -> Vec<ActionSpec>;
    /// Verify the connection with a real API call.
    async fn test(&self) -> Result<String>;
    async fn execute(&self, action: &str, args: Value) -> Result<Value>;
}

/// Shared HTTP helpers so every connector normalizes errors identically.
pub struct ApiClient {
    pub http: Arc<dyn HttpTransport>,
    pub base_url: String,
}

impl ApiClient {
    pub fn new(http: Arc<dyn HttpTransport>, base_url: impl Into<String>) -> Self {
        Self {
            http,
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }

    pub async fn send(&self, request: HttpRequest) -> Result<Value> {
        let response = self.http.execute(request).await?;
        if !response.is_success() {
            return Err(kaal_ai::errors::normalize_http_error(
                response.status,
                &response.text(),
            ));
        }
        if response.body.is_empty() {
            return Ok(Value::Null);
        }
        response.json()
    }

    pub async fn get(&self, path: &str, headers: &[(String, String)]) -> Result<Value> {
        let mut request = HttpRequest::get(format!("{}{}", self.base_url, path))
            .timeout(std::time::Duration::from_secs(45));
        for (name, value) in headers {
            request = request.header(name.clone(), value.clone());
        }
        self.send(request).await
    }

    pub async fn send_json(
        &self,
        method: &str,
        path: &str,
        body: Value,
        headers: &[(String, String)],
    ) -> Result<Value> {
        let mut request = HttpRequest::post_json(format!("{}{}", self.base_url, path), body)
            .timeout(std::time::Duration::from_secs(45));
        request.method = method.to_string();
        for (name, value) in headers {
            request = request.header(name.clone(), value.clone());
        }
        self.send(request).await
    }
}

fn secret(store: &SharedCredentialStore, config: &IntegrationConfig) -> Result<SecretString> {
    let key = config.credential_key.as_ref().ok_or_else(|| {
        KaalError::Config(format!("{} has no credential configured", config.name))
    })?;
    store.get(key)?.ok_or_else(|| {
        KaalError::Auth(format!(
            "{} has no saved credential; add it in Settings → Integrations",
            config.name
        ))
    })
}

/// Build a connector for a configuration.
pub fn build(
    config: &IntegrationConfig,
    credentials: SharedCredentialStore,
    http: Arc<dyn HttpTransport>,
) -> Result<Arc<dyn Connector>> {
    if !config.enabled {
        return Err(KaalError::Config(format!(
            "{} integration is disabled",
            config.name
        )));
    }
    match config.kind {
        IntegrationKind::GitHub => {
            let token = secret(&credentials, config)?;
            Ok(Arc::new(GitHubConnector::new(
                http,
                config.name.clone(),
                token,
                config
                    .setting("base_url")
                    .unwrap_or("https://api.github.com")
                    .to_string(),
            )))
        }
        IntegrationKind::Gmail
        | IntegrationKind::GoogleCalendar
        | IntegrationKind::GoogleDrive
        | IntegrationKind::GoogleSheets => {
            let credential = secret(&credentials, config).map_err(|error| match error {
                KaalError::Auth(_) => KaalError::Auth(format!(
                    "{} has no Google credential yet. Connect the account in \
                     Settings → Integrations → Google account.",
                    config.name
                )),
                other => other,
            })?;
            Ok(Arc::new(GoogleConnector::new(http, config, credential)?))
        }
        IntegrationKind::WhatsApp => Ok(Arc::new(WhatsAppConnector::new(
            http,
            config,
            secret(&credentials, config)?,
        )?)),
        IntegrationKind::OneDrive => Ok(Arc::new(OneDriveConnector::new(
            http,
            config.name.clone(),
            secret(&credentials, config)?,
        ))),
        IntegrationKind::Dropbox => Ok(Arc::new(DropboxConnector::new(
            http,
            config.name.clone(),
            secret(&credentials, config)?,
        ))),
        IntegrationKind::PostgreSql => Ok(Arc::new(database::PostgresConnector::new(
            config,
            secret(&credentials, config)?,
        )?)),
        IntegrationKind::MongoDb => Ok(Arc::new(database::MongoConnector::new(
            config,
            secret(&credentials, config)?,
        )?)),
        IntegrationKind::RestApi => Ok(Arc::new(rest::RestConnector::new(
            http,
            config,
            secret(&credentials, config).ok(),
        )?)),
    }
}

pub mod database;
pub mod rest;

/// Exposes connector actions as agent tools: `integration.<kind>.<action>`.
pub struct IntegrationTool {
    pub connector: Arc<dyn Connector>,
    pub action: ActionSpec,
}

#[async_trait]
impl Tool for IntegrationTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: format!(
                "integration.{}.{}",
                self.connector.kind().as_str(),
                self.action.name
            ),
            description: format!("[{}] {}", self.connector.name(), self.action.description),
            input_schema: self.action.input_schema.clone(),
            category: ToolCategory::Integration,
            risk: if self.action.write {
                RiskLevel::Medium
            } else {
                RiskLevel::Low
            },
            requires_approval: self.action.write,
            source: ToolSource::Integration,
        }
    }

    async fn invoke(&self, _ctx: &ToolContext, call: &ToolCall) -> Result<ToolOutcome> {
        let value = self
            .connector
            .execute(self.action.name, call.arguments.clone())
            .await?;
        let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string());
        Ok(ToolOutcome::text(kaal_core::text::fence_untrusted(
            &format!("integration:{}", self.connector.name()),
            &text,
        )))
    }
}

/// Build tools for every enabled integration.
pub fn integration_tools(connectors: &[Arc<dyn Connector>]) -> Vec<Arc<dyn Tool>> {
    let mut tools: Vec<Arc<dyn Tool>> = Vec::new();
    for connector in connectors {
        for action in connector.actions() {
            tools.push(Arc::new(IntegrationTool {
                connector: connector.clone(),
                action,
            }));
        }
    }
    tools
}

/// Metadata for the Integrations screen.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationCatalogEntry {
    pub kind: IntegrationKind,
    pub name: &'static str,
    pub description: &'static str,
    pub auth: &'static str,
    pub settings: Vec<&'static str>,
}

pub fn catalog() -> Vec<IntegrationCatalogEntry> {
    vec![
        IntegrationCatalogEntry {
            kind: IntegrationKind::GitHub,
            name: "GitHub",
            description: "Repositories, issues, pull requests and files.",
            auth: "personal access token",
            settings: vec!["base_url"],
        },
        IntegrationCatalogEntry {
            kind: IntegrationKind::Gmail,
            name: "Gmail",
            description: "Search and read mail, send messages.",
            auth: "OAuth2 refresh token",
            settings: vec!["client_id", "client_secret"],
        },
        IntegrationCatalogEntry {
            kind: IntegrationKind::GoogleCalendar,
            name: "Google Calendar",
            description: "List and create events.",
            auth: "OAuth2 refresh token",
            settings: vec!["client_id", "client_secret", "calendar_id"],
        },
        IntegrationCatalogEntry {
            kind: IntegrationKind::GoogleDrive,
            name: "Google Drive",
            description: "List and inspect files.",
            auth: "OAuth2 refresh token",
            settings: vec!["client_id", "client_secret"],
        },
        IntegrationCatalogEntry {
            kind: IntegrationKind::GoogleSheets,
            name: "Google Sheets",
            description: "Read and append rows.",
            auth: "OAuth2 refresh token",
            settings: vec!["client_id", "client_secret"],
        },
        IntegrationCatalogEntry {
            kind: IntegrationKind::WhatsApp,
            name: "WhatsApp Business",
            description: "Official Business Platform messaging and templates.",
            auth: "system user access token",
            settings: vec!["phone_number_id", "waba_id", "verify_token"],
        },
        IntegrationCatalogEntry {
            kind: IntegrationKind::OneDrive,
            name: "OneDrive",
            description: "Browse and upload files.",
            auth: "OAuth2 access token",
            settings: vec![],
        },
        IntegrationCatalogEntry {
            kind: IntegrationKind::Dropbox,
            name: "Dropbox",
            description: "Browse and upload files.",
            auth: "access token",
            settings: vec![],
        },
        IntegrationCatalogEntry {
            kind: IntegrationKind::PostgreSql,
            name: "PostgreSQL",
            description: "Read-only SQL queries against a database.",
            auth: "connection string",
            settings: vec!["max_rows"],
        },
        IntegrationCatalogEntry {
            kind: IntegrationKind::MongoDb,
            name: "MongoDB",
            description: "Query and insert documents.",
            auth: "connection URI",
            settings: vec!["database"],
        },
        IntegrationCatalogEntry {
            kind: IntegrationKind::RestApi,
            name: "Custom REST API",
            description: "Call any HTTP endpoint with optional bearer auth.",
            auth: "optional bearer token",
            settings: vec!["base_url", "auth_header"],
        },
    ]
}

/// Action names a connector of this kind exposes. Built from the connector
/// itself so the UI and the tool registry can never drift apart.
pub fn catalog_actions(kind: IntegrationKind) -> Vec<&'static str> {
    probe_connector(kind)
        .map(|connector| {
            connector
                .actions()
                .into_iter()
                .map(|action| action.name)
                .collect()
        })
        .unwrap_or_default()
}

struct NoTransport;

#[async_trait]
impl HttpTransport for NoTransport {
    async fn execute(&self, _request: HttpRequest) -> Result<kaal_core::HttpResponse> {
        Err(KaalError::Internal(
            "connector probe has no transport".into(),
        ))
    }

    async fn execute_stream(&self, _request: HttpRequest) -> Result<(u16, kaal_core::ByteStream)> {
        Err(KaalError::Internal(
            "connector probe has no transport".into(),
        ))
    }
}

/// Construct a connector with placeholder credentials; nothing is called.
fn probe_connector(kind: IntegrationKind) -> Option<Arc<dyn Connector>> {
    let store: SharedCredentialStore = Arc::new(kaal_security::MemoryCredentialStore::new());
    let mut config = IntegrationConfig::new(kind, "probe");
    for (key, value) in [
        ("client_id", "probe"),
        ("client_secret", "probe"),
        ("phone_number_id", "probe"),
        ("base_url", "https://example.com"),
    ] {
        config.settings.insert(key.to_string(), value.to_string());
    }
    if let Some(key) = config.credential_key.as_deref() {
        store.set(key, "probe").ok()?;
    }
    build(&config, store, Arc::new(NoTransport)).ok()
}

/// Validate before saving; catches the common mistakes early.
pub fn validate_config(config: &IntegrationConfig) -> Result<()> {
    if config.name.trim().is_empty() {
        return Err(KaalError::InvalidInput(
            "integration name is required".into(),
        ));
    }
    match config.kind {
        IntegrationKind::RestApi => {
            let url = config.require_setting("base_url")?;
            if !(url.starts_with("https://") || url.starts_with("http://127.0.0.1")) {
                return Err(KaalError::InvalidInput(
                    "custom REST APIs must use https (or localhost)".into(),
                ));
            }
        }
        IntegrationKind::PostgreSql | IntegrationKind::MongoDb => {
            if config.credential_key.is_none() {
                return Err(KaalError::InvalidInput(
                    "a connection string is required".into(),
                ));
            }
        }
        IntegrationKind::WhatsApp => {
            config.require_setting("phone_number_id")?;
        }
        IntegrationKind::GoogleSheets => {
            config.require_setting("spreadsheet_id")?;
        }
        _ => {}
    }
    Ok(())
}

/// Encode bytes for APIs that expect base64url without padding.
pub fn base64url(bytes: &[u8]) -> String {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Store a credential for an integration, validating it is non-empty.
pub fn save_credential(
    store: &SharedCredentialStore,
    config: &IntegrationConfig,
    value: &str,
) -> Result<()> {
    let key = config
        .credential_key
        .as_ref()
        .ok_or_else(|| KaalError::Config(format!("{} has no credential slot", config.name)))?;
    if value.trim().is_empty() {
        return Err(KaalError::InvalidInput("credential is empty".into()));
    }
    store.set(key, value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kaal_ai::testing::MockTransport;
    use kaal_security::MemoryCredentialStore;

    #[test]
    fn catalog_covers_every_kind() {
        let catalog = catalog();
        for kind in [
            IntegrationKind::GitHub,
            IntegrationKind::Gmail,
            IntegrationKind::GoogleCalendar,
            IntegrationKind::GoogleDrive,
            IntegrationKind::GoogleSheets,
            IntegrationKind::WhatsApp,
            IntegrationKind::OneDrive,
            IntegrationKind::Dropbox,
            IntegrationKind::PostgreSql,
            IntegrationKind::MongoDb,
            IntegrationKind::RestApi,
        ] {
            assert!(
                catalog.iter().any(|entry| entry.kind == kind),
                "missing {kind:?}"
            );
        }
    }

    #[tokio::test]
    async fn missing_credentials_are_actionable() {
        let store: SharedCredentialStore = Arc::new(MemoryCredentialStore::new());
        let config = IntegrationConfig::new(IntegrationKind::GitHub, "GitHub");
        let error = build(&config, store, MockTransport::new(vec![]))
            .err()
            .unwrap();
        assert!(matches!(error, KaalError::Auth(_)));
        assert!(error.to_string().contains("Settings"));
    }

    #[tokio::test]
    async fn disabled_integrations_do_not_build() {
        let store: SharedCredentialStore = Arc::new(MemoryCredentialStore::new());
        let mut config = IntegrationConfig::new(IntegrationKind::GitHub, "GitHub");
        config.enabled = false;
        let error = build(&config, store, MockTransport::new(vec![]))
            .err()
            .unwrap();
        assert!(error.to_string().contains("disabled"));
    }

    #[tokio::test]
    async fn github_actions_become_tools() {
        let store: SharedCredentialStore = Arc::new(MemoryCredentialStore::new());
        let config = IntegrationConfig::new(IntegrationKind::GitHub, "GitHub");
        save_credential(&store, &config, "ghp_test").unwrap();
        let connector = build(&config, store, MockTransport::new(vec![])).unwrap();
        let tools = integration_tools(&[connector]);
        assert!(
            tools
                .iter()
                .any(|t| t.spec().name == "integration.github.list_issues")
        );
        let write_tool = tools
            .iter()
            .find(|t| t.spec().name == "integration.github.create_issue")
            .unwrap();
        assert!(write_tool.spec().requires_approval);
    }

    #[test]
    fn rest_api_requires_https() {
        let mut config = IntegrationConfig::new(IntegrationKind::RestApi, "Internal API");
        config
            .settings
            .insert("base_url".into(), "http://example.com".into());
        assert!(validate_config(&config).is_err());
        config
            .settings
            .insert("base_url".into(), "https://example.com".into());
        assert!(validate_config(&config).is_ok());
    }

    #[test]
    fn base64url_has_no_padding() {
        assert_eq!(base64url(b"hi"), "aGk");
    }
}
