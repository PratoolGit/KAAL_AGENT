//! Native Google sign-in for the desktop app.
//!
//! Flow: OAuth 2.0 authorization code + PKCE, opened in the user's default
//! browser, returned to a loopback listener that exists only for that one
//! authorization. Identity (`openid email profile`) is requested on connect;
//! Gmail, Drive, Calendar and Sheets are added later, one service at a time,
//! with incremental authorization.
//!
//! Secrets: the refresh token (and the optional non-confidential client secret)
//! live in the OS credential vault. SQLite keeps only non-secret metadata
//! (account email, subject, granted scopes). Nothing here ever returns a token.

pub mod browser;
pub mod callback;

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use bytes::Bytes;
use chrono::{DateTime, Utc};
use kaal_core::{
    HttpRequest, HttpTransport, IntegrationKind, KaalError, PermissionCategory, Result,
};
use kaal_integrations::oauth::{OAuthCredential, TokenCache, encode_form, urlencode};
use kaal_security::SharedCredentialStore;
use kaal_security::audit;
use kaal_storage::Database;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use crate::state::AppState;
use browser::BrowserOpener;
use callback::{CallbackResult, LoopbackCallback};

/// Vault key that holds the connected Google account credential.
pub const ACCOUNT_VAULT_KEY: &str = "google.account";
/// Vault key that holds an optional client secret entered by the user.
pub const CLIENT_SECRET_KEY: &str = "google.oauth.client_secret";
/// Vault key that holds the account credential used by the connectors.
pub const SERVICE_VAULT_PREFIX: &str = "google.service.";
/// Setting (SQLite) that holds non-secret account metadata.
pub const ACCOUNT_SETTING_KEY: &str = "google.account";
/// Setting that holds the OAuth client id entered by the user.
pub const CLIENT_ID_SETTING_KEY: &str = "google.oauth.client_id";
/// Where the Google account page lives for revoking consent outside KAAL.
pub const PERMISSIONS_URL: &str = "https://myaccount.google.com/permissions";

/// Identity scopes are the only scopes requested by "Connect Google".
pub const IDENTITY_SCOPES: [&str; 3] = ["openid", "email", "profile"];

const FLOW_TIMEOUT: Duration = Duration::from_secs(300);
const FLOW_RETENTION: Duration = Duration::from_secs(1800);
const DEFAULT_AUTHORIZE_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const DEFAULT_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const DEFAULT_REVOKE_URL: &str = "https://oauth2.googleapis.com/revoke";
const DEFAULT_USERINFO_URL: &str = "https://openidconnect.googleapis.com/v1/userinfo";

// ---------------------------------------------------------------------------
// Scopes and services
// ---------------------------------------------------------------------------

/// A Google service the agent can use once the account grants its scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoogleService {
    Gmail,
    GoogleDrive,
    GoogleCalendar,
    GoogleSheets,
}

impl GoogleService {
    pub const ALL: [Self; 4] = [
        Self::Gmail,
        Self::GoogleDrive,
        Self::GoogleCalendar,
        Self::GoogleSheets,
    ];

    pub fn as_str(&self) -> &'static str {
        self.kind().as_str()
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value.trim() {
            "gmail" => Self::Gmail,
            "google_drive" | "drive" => Self::GoogleDrive,
            "google_calendar" | "calendar" => Self::GoogleCalendar,
            "google_sheets" | "sheets" => Self::GoogleSheets,
            _ => return None,
        })
    }

    pub fn display_name(&self) -> &'static str {
        self.kind().display_name()
    }

    pub fn kind(&self) -> IntegrationKind {
        match self {
            Self::Gmail => IntegrationKind::Gmail,
            Self::GoogleDrive => IntegrationKind::GoogleDrive,
            Self::GoogleCalendar => IntegrationKind::GoogleCalendar,
            Self::GoogleSheets => IntegrationKind::GoogleSheets,
        }
    }

    pub fn from_kind(kind: IntegrationKind) -> Option<Self> {
        Self::ALL.into_iter().find(|service| service.kind() == kind)
    }

    /// The single OAuth scope this service needs.
    pub fn scope(&self) -> &'static str {
        match self {
            Self::Gmail => "https://www.googleapis.com/auth/gmail.modify",
            Self::GoogleDrive => "https://www.googleapis.com/auth/drive.readonly",
            Self::GoogleCalendar => "https://www.googleapis.com/auth/calendar",
            Self::GoogleSheets => "https://www.googleapis.com/auth/spreadsheets",
        }
    }

    /// Human wording for the consent summary in the UI.
    pub fn permission_label(&self) -> &'static str {
        match self {
            Self::Gmail => "Gmail: read, search, draft and send mail",
            Self::GoogleDrive => "Google Drive: read metadata and file names",
            Self::GoogleCalendar => "Google Calendar: read and create events",
            Self::GoogleSheets => "Google Sheets: read and append rows",
        }
    }
}

/// Scope → UI wording. Unknown scopes are shown verbatim, never hidden.
pub fn scope_label(scope: &str) -> String {
    match scope {
        "openid" | "email" | "profile" => "Basic Google profile (name, email, picture)".into(),
        other => GoogleService::ALL
            .into_iter()
            .find(|service| service.scope() == other)
            .map(|service| service.permission_label().to_string())
            .unwrap_or_else(|| other.to_string()),
    }
}

/// Scopes requested for a set of services: identity plus each service scope.
pub fn scopes_for(services: &[GoogleService]) -> Vec<String> {
    let mut scopes: Vec<String> = IDENTITY_SCOPES.iter().map(|s| s.to_string()).collect();
    for service in services {
        if !scopes.iter().any(|scope| scope == service.scope()) {
            scopes.push(service.scope().to_string());
        }
    }
    scopes
}

fn push_unique(scopes: &mut Vec<String>, scope: &str) {
    if !scopes.iter().any(|existing| existing == scope) {
        scopes.push(scope.to_string());
    }
}

// ---------------------------------------------------------------------------
// Provider endpoints
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Endpoints {
    pub authorize: String,
    pub token: String,
    pub revoke: String,
    pub userinfo: String,
}

impl Endpoints {
    pub fn google() -> Self {
        Self {
            authorize: DEFAULT_AUTHORIZE_URL.into(),
            token: DEFAULT_TOKEN_URL.into(),
            revoke: DEFAULT_REVOKE_URL.into(),
            userinfo: DEFAULT_USERINFO_URL.into(),
        }
    }
}

// ---------------------------------------------------------------------------
// Client registration (client id + optional, non-confidential secret)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientSource {
    /// Saved locally by the user (SQLite for the id, vault for the secret).
    Saved,
    /// `KAAL_GOOGLE_CLIENT_ID` / `KAAL_GOOGLE_CLIENT_SECRET`.
    Environment,
    /// `<data dir>/config/google-oauth.json`.
    File,
}

impl ClientSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Saved => "saved",
            Self::Environment => "environment",
            Self::File => "file",
        }
    }
}

#[derive(Debug, Clone)]
pub struct GoogleClient {
    pub client_id: String,
    pub client_secret: Option<String>,
    pub source: ClientSource,
}

/// What the UI may know about the local client registration.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientView {
    pub configured: bool,
    pub client_id: Option<String>,
    pub source: Option<String>,
    pub has_secret: bool,
    pub error: Option<String>,
}

pub fn validate_client_id(client_id: &str) -> Result<()> {
    let trimmed = client_id.trim();
    if trimmed.is_empty() {
        return Err(KaalError::InvalidInput(
            "a Google OAuth client id is required".into(),
        ));
    }
    if trimmed.contains(char::is_whitespace) {
        return Err(KaalError::InvalidInput(
            "the Google OAuth client id contains whitespace".into(),
        ));
    }
    if !trimmed.ends_with(".apps.googleusercontent.com") {
        return Err(KaalError::InvalidInput(
            "that is not a Google OAuth client id (they end with .apps.googleusercontent.com)"
                .into(),
        ));
    }
    Ok(())
}

fn non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Resolve the client registration. A saved id wins over the environment,
/// which wins over the local JSON file.
pub async fn resolve_client(
    db: &Database,
    vault: &SharedCredentialStore,
    data_dir: &Path,
) -> Result<GoogleClient> {
    if let Some(client_id) = db
        .get_setting(CLIENT_ID_SETTING_KEY)
        .await?
        .as_ref()
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
    {
        validate_client_id(&client_id)?;
        let secret = vault
            .get(CLIENT_SECRET_KEY)?
            .and_then(|secret| non_empty(Some(secret.expose())));
        return Ok(GoogleClient {
            client_id,
            client_secret: secret,
            source: ClientSource::Saved,
        });
    }
    if let Some(client_id) = non_empty(std::env::var("KAAL_GOOGLE_CLIENT_ID").ok().as_deref()) {
        validate_client_id(&client_id)?;
        let secret = non_empty(std::env::var("KAAL_GOOGLE_CLIENT_SECRET").ok().as_deref());
        return Ok(GoogleClient {
            client_id,
            client_secret: secret,
            source: ClientSource::Environment,
        });
    }
    if let Some(client) = read_client_file(data_dir)? {
        return Ok(client);
    }
    Err(KaalError::Config(
        "Google sign-in needs an OAuth client id. Add one under Settings → Integrations → \
         Google account, set KAAL_GOOGLE_CLIENT_ID, or create config/google-oauth.json in the \
         KAAL data folder. See docs/GOOGLE_ACCOUNT.md."
            .into(),
    ))
}

fn client_file_path(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("config").join("google-oauth.json")
}

fn read_client_file(data_dir: &Path) -> Result<Option<GoogleClient>> {
    let path = client_file_path(data_dir);
    if !path.exists() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(&path)
        .map_err(|error| KaalError::Config(format!("cannot read {}: {error}", path.display())))?;
    let parsed: Value = serde_json::from_str(&raw).map_err(|error| {
        KaalError::Config(format!("{} is not valid JSON: {error}", path.display()))
    })?;
    let client_id = non_empty(parsed.get("client_id").and_then(Value::as_str))
        .ok_or_else(|| KaalError::Config(format!("{} has no `client_id`", path.display())))?;
    validate_client_id(&client_id)?;
    let client_secret = non_empty(parsed.get("client_secret").and_then(Value::as_str));
    restrict_file_permissions(&path);
    Ok(Some(GoogleClient {
        client_id,
        client_secret,
        source: ClientSource::File,
    }))
}

/// The file holds an optional client secret, so tighten it if the user created
/// it with a loose mode.
fn restrict_file_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

pub async fn client_view(state: &AppState) -> ClientView {
    match resolve_client(&state.db, &state.vault, &state.data_dir).await {
        Ok(client) => ClientView {
            configured: true,
            client_id: Some(client.client_id),
            source: Some(client.source.as_str().to_string()),
            has_secret: client.client_secret.is_some(),
            error: None,
        },
        Err(error) => ClientView {
            configured: false,
            client_id: None,
            source: None,
            has_secret: false,
            error: Some(error.to_string()),
        },
    }
}

/// Save the local client id (SQLite, non-secret) and optional secret (vault).
pub async fn save_client(
    state: &AppState,
    client_id: &str,
    client_secret: Option<&str>,
) -> Result<ClientView> {
    validate_client_id(client_id)?;
    state
        .db
        .set_setting(CLIENT_ID_SETTING_KEY, json!(client_id.trim()))
        .await?;
    if let Some(secret) = client_secret.map(str::trim).filter(|s| !s.is_empty()) {
        state.vault.set(CLIENT_SECRET_KEY, secret)?;
    }
    state
        .audit
        .record(audit::entry(
            "google.client.configured",
            PermissionCategory::SecretAccess,
            Some("google".into()),
            "success",
            None,
        ))
        .await;
    Ok(client_view(state).await)
}

/// Remove the local client registration (id and secret).
pub async fn clear_client(state: &AppState) -> Result<ClientView> {
    state
        .db
        .set_setting(CLIENT_ID_SETTING_KEY, Value::Null)
        .await?;
    state.vault.delete(CLIENT_SECRET_KEY)?;
    Ok(client_view(state).await)
}

// ---------------------------------------------------------------------------
// PKCE, state and the authorization URL
// ---------------------------------------------------------------------------

pub fn random_state() -> String {
    use rand::Rng;
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn random_verifier() -> String {
    use rand::Rng;
    let mut bytes = [0u8; 48];
    rand::rng().fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub fn code_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

/// Build the consent URL. `prompt=consent` is what makes Google return a
/// refresh token on every authorization, including incremental ones.
pub fn authorization_url(
    endpoints: &Endpoints,
    client_id: &str,
    redirect_uri: &str,
    scopes: &[String],
    state: &str,
    challenge: &str,
    login_hint: Option<&str>,
) -> String {
    let mut url = format!("{}?response_type=code", endpoints.authorize);
    url.push_str(&format!("&client_id={}", urlencode(client_id)));
    url.push_str(&format!("&redirect_uri={}", urlencode(redirect_uri)));
    url.push_str(&format!("&scope={}", urlencode(&scopes.join(" "))));
    url.push_str(&format!("&state={}", urlencode(state)));
    url.push_str(&format!(
        "&code_challenge={challenge}&code_challenge_method=S256"
    ));
    url.push_str("&access_type=offline");
    url.push_str("&prompt=consent");
    url.push_str("&include_granted_scopes=true");
    if let Some(email) = login_hint.map(str::trim).filter(|value| !value.is_empty()) {
        url.push_str(&format!("&login_hint={}", urlencode(email)));
    }
    url
}

// ---------------------------------------------------------------------------
// Token exchange and identity
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct TokenGrant {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub scopes: Vec<String>,
}

fn parse_scope_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_str)
        .map(|raw| raw.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default()
}

/// Exchange an authorization code for tokens (PKCE `code_verifier` included).
pub async fn exchange_code(
    http: &Arc<dyn HttpTransport>,
    endpoints: &Endpoints,
    client: &GoogleClient,
    code: &str,
    redirect_uri: &str,
    verifier: &str,
) -> Result<TokenGrant> {
    let mut form = vec![
        ("grant_type".to_string(), "authorization_code".to_string()),
        ("code".to_string(), code.to_string()),
        ("client_id".to_string(), client.client_id.clone()),
        ("redirect_uri".to_string(), redirect_uri.to_string()),
        ("code_verifier".to_string(), verifier.to_string()),
    ];
    if let Some(secret) = client.client_secret.as_deref() {
        form.push(("client_secret".to_string(), secret.to_string()));
    }
    let request = HttpRequest {
        method: "POST".into(),
        url: endpoints.token.clone(),
        headers: [(
            "content-type".to_string(),
            "application/x-www-form-urlencoded".to_string(),
        )]
        .into_iter()
        .collect(),
        body: Some(Bytes::from(encode_form(&form))),
        timeout: Duration::from_secs(45),
    };
    let response = http.execute(request).await?;
    if !response.is_success() {
        return Err(KaalError::Auth(format!(
            "Google rejected the sign-in code ({}): {}",
            response.status,
            provider_message(&response.text())
        )));
    }
    let value = response.json()?;
    let access_token = value
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|token| !token.trim().is_empty())
        .ok_or_else(|| KaalError::Auth("Google returned no access token".into()))?
        .to_string();
    Ok(TokenGrant {
        access_token,
        refresh_token: non_empty(value.get("refresh_token").and_then(Value::as_str)),
        scopes: parse_scope_list(value.get("scope")),
    })
}

fn provider_message(body: &str) -> String {
    let parsed = serde_json::from_str::<Value>(body).ok();
    let field = |name: &str| {
        parsed
            .as_ref()
            .and_then(|value| value.get(name))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let message = match (field("error"), field("error_description")) {
        (Some(error), Some(description)) if description != error => {
            format!("{error}: {description}")
        }
        (Some(error), _) => error,
        (None, Some(description)) => description,
        (None, None) => body.trim().chars().take(180).collect(),
    };
    message.replace('\n', " ")
}

/// The verified Google identity behind an access token.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleIdentity {
    pub sub: String,
    pub email: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub picture: Option<String>,
    #[serde(default)]
    pub email_verified: bool,
}

/// Ask Google who the access token belongs to. The userinfo endpoint is
/// authenticated by TLS and the bearer token, so no JWT parsing is involved.
pub async fn fetch_identity(
    http: &Arc<dyn HttpTransport>,
    endpoints: &Endpoints,
    access_token: &str,
) -> Result<GoogleIdentity> {
    let request = HttpRequest::get(endpoints.userinfo.clone())
        .bearer(access_token)
        .timeout(Duration::from_secs(30));
    let response = http.execute(request).await?;
    if !response.is_success() {
        return Err(KaalError::Auth(format!(
            "Google would not confirm the account identity ({}): {}",
            response.status,
            provider_message(&response.text())
        )));
    }
    let value = response.json()?;
    let sub = value
        .get("sub")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| KaalError::Auth("Google returned no account id".into()))?
        .to_string();
    let email = value
        .get("email")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            KaalError::Auth(
                "Google returned no email address. Grant the `email` scope and connect again."
                    .into(),
            )
        })?
        .to_string();
    let email_verified = value
        .get("email_verified")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !email_verified {
        return Err(KaalError::Auth(
            "Google reports that this account's email address is not verified, so KAAL will not \
             use it."
                .into(),
        ));
    }
    Ok(GoogleIdentity {
        sub,
        email,
        name: non_empty(value.get("name").and_then(Value::as_str)),
        picture: non_empty(value.get("picture").and_then(Value::as_str)),
        email_verified,
    })
}

/// Refresh an access token from a stored credential.
pub async fn access_token_from(
    http: &Arc<dyn HttpTransport>,
    endpoints: &Endpoints,
    credential: &OAuthCredential,
) -> Result<String> {
    TokenCache::new(
        http.clone(),
        endpoints.token.clone(),
        credential.clone(),
        Vec::new(),
    )
    .access_token()
    .await
}

// ---------------------------------------------------------------------------
// Account metadata
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleAccount {
    pub email: String,
    pub sub: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub picture: Option<String>,
    pub client_id: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    pub connected_at: DateTime<Utc>,
    pub checked_at: DateTime<Utc>,
    #[serde(default)]
    pub last_error: Option<String>,
}

impl GoogleAccount {
    pub async fn load(db: &Database) -> Result<Option<Self>> {
        let Some(value) = db.get_setting(ACCOUNT_SETTING_KEY).await? else {
            return Ok(None);
        };
        if value.is_null() {
            return Ok(None);
        }
        serde_json::from_value(value).map(Some).map_err(|error| {
            KaalError::Storage(format!("the saved Google account is corrupt: {error}"))
        })
    }

    pub async fn save(&self, db: &Database) -> Result<()> {
        let value = serde_json::to_value(self).map_err(|error| {
            KaalError::Internal(format!("cannot encode the Google account: {error}"))
        })?;
        db.set_setting(ACCOUNT_SETTING_KEY, value).await
    }

    pub async fn clear(db: &Database) -> Result<()> {
        db.set_setting(ACCOUNT_SETTING_KEY, Value::Null).await
    }

    pub fn has_scope(&self, scope: &str) -> bool {
        self.scopes.iter().any(|granted| granted == scope)
    }

    pub fn has_service(&self, service: GoogleService) -> bool {
        self.has_scope(service.scope())
    }

    pub fn services(&self) -> Vec<GoogleService> {
        GoogleService::ALL
            .into_iter()
            .filter(|service| self.has_service(*service))
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Flow broker
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Purpose {
    /// Connect (or reconnect) the account and activate the listed services.
    Connect { services: Vec<GoogleService> },
    /// Add one service's permission to an already connected account.
    AuthorizeService(GoogleService),
}

impl Purpose {
    pub fn services(&self) -> Vec<GoogleService> {
        match self {
            Self::Connect { services } => services.clone(),
            Self::AuthorizeService(service) => vec![*service],
        }
    }

    fn describe(&self) -> String {
        match self {
            Self::Connect { services } if services.is_empty() => "Connect a Google account".into(),
            Self::Connect { services } => format!(
                "Connect a Google account with {}",
                services
                    .iter()
                    .map(|service| service.display_name())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::AuthorizeService(service) => {
                format!("Authorize {}", service.display_name())
            }
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowView {
    pub id: String,
    /// `pending`, `succeeded`, `cancelled`, `timed_out` or `error`.
    pub status: String,
    pub purpose: String,
    pub email: Option<String>,
    pub services: Vec<String>,
    pub error: Option<String>,
    pub open_error: Option<String>,
    pub auth_url: String,
    pub redirect_uri: String,
    pub started_at: DateTime<Utc>,
}

enum FlowOutcome {
    Succeeded {
        email: String,
        services: Vec<String>,
    },
    Cancelled(String),
    TimedOut(String),
    Failed(String),
}

struct FlowEntry {
    view: FlowView,
    cancel: CancellationToken,
    started: Instant,
}

/// In-memory registry of in-flight Google authorizations.
pub struct GoogleFlows {
    flows: RwLock<HashMap<String, FlowEntry>>,
    opener: RwLock<Arc<dyn BrowserOpener>>,
    timeout: Duration,
}

impl Default for GoogleFlows {
    fn default() -> Self {
        Self::new()
    }
}

impl GoogleFlows {
    pub fn new() -> Self {
        Self {
            flows: RwLock::new(HashMap::new()),
            opener: RwLock::new(browser::default_opener()),
            timeout: FLOW_TIMEOUT,
        }
    }

    /// Replace the browser opener (tests, or a platform shell that owns it).
    pub fn use_opener(&self, opener: Arc<dyn BrowserOpener>) {
        *self.opener.write() = opener;
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    fn insert(&self, view: FlowView, cancel: CancellationToken) {
        let mut flows = self.flows.write();
        flows.retain(|_, entry| entry.started.elapsed() < FLOW_RETENTION);
        flows.insert(
            view.id.clone(),
            FlowEntry {
                view,
                cancel,
                started: Instant::now(),
            },
        );
    }

    pub fn get(&self, id: &str) -> Option<FlowView> {
        let mut flows = self.flows.write();
        flows.retain(|_, entry| entry.started.elapsed() < FLOW_RETENTION);
        flows.get(id).map(|entry| entry.view.clone())
    }

    pub fn cancel(&self, id: &str) -> Option<FlowView> {
        let mut flows = self.flows.write();
        let entry = flows.get_mut(id)?;
        if entry.view.status == "pending" {
            entry.view.status = "cancelled".into();
            entry.view.error = Some("Sign-in was cancelled.".into());
            entry.cancel.cancel();
        }
        Some(entry.view.clone())
    }

    fn finish(&self, id: &str, outcome: FlowOutcome) {
        let mut flows = self.flows.write();
        let Some(entry) = flows.get_mut(id) else {
            return;
        };
        if entry.view.status != "pending" {
            return;
        }
        match outcome {
            FlowOutcome::Succeeded { email, services } => {
                entry.view.status = "succeeded".into();
                entry.view.email = Some(email);
                entry.view.services = services;
                entry.view.error = None;
            }
            FlowOutcome::Cancelled(message) => {
                entry.view.status = "cancelled".into();
                entry.view.error = Some(message);
            }
            FlowOutcome::TimedOut(message) => {
                entry.view.status = "timed_out".into();
                entry.view.error = Some(message);
            }
            FlowOutcome::Failed(message) => {
                entry.view.status = "error".into();
                entry.view.error = Some(message);
            }
        }
    }

    fn open(&self, url: &str) -> Result<()> {
        self.opener.read().open(url)
    }
}

/// Start an authorization with the system browser.
pub async fn start_flow(state: &Arc<AppState>, purpose: Purpose) -> Result<FlowView> {
    let client = resolve_client(&state.db, &state.vault, &state.data_dir).await?;
    let listener = LoopbackCallback::bind().await?;
    let redirect_uri = listener.redirect_uri();
    let endpoints = Endpoints::google();
    let account = GoogleAccount::load(&state.db).await?;

    // Incremental authorization: keep everything already granted so Google does
    // not have to re-prompt for scopes the account already consented to.
    let mut scopes = scopes_for(&[]);
    if let Some(account) = account.as_ref() {
        for scope in &account.scopes {
            if !scopes.iter().any(|existing| existing == scope) {
                scopes.push(scope.clone());
            }
        }
    }
    for service in purpose.services() {
        if !scopes.iter().any(|existing| existing == service.scope()) {
            scopes.push(service.scope().to_string());
        }
    }

    let state_value = random_state();
    let verifier = random_verifier();
    let challenge = code_challenge(&verifier);
    let auth_url = authorization_url(
        &endpoints,
        &client.client_id,
        &redirect_uri,
        &scopes,
        &state_value,
        &challenge,
        account.as_ref().map(|account| account.email.as_str()),
    );

    let id = uuid::Uuid::new_v4().to_string();
    let view = FlowView {
        id: id.clone(),
        status: "pending".into(),
        purpose: purpose.describe(),
        email: account.as_ref().map(|account| account.email.clone()),
        services: purpose
            .services()
            .iter()
            .map(|service| service.as_str().to_string())
            .collect(),
        error: None,
        open_error: None,
        auth_url: auth_url.clone(),
        redirect_uri: redirect_uri.clone(),
        started_at: Utc::now(),
    };
    let cancel = CancellationToken::new();
    state.google.insert(view.clone(), cancel.clone());

    // A browser that refuses to open must not kill the flow: the UI shows the
    // authorization link so the user can paste it into a browser themselves.
    let open_error = state
        .google
        .open(&auth_url)
        .err()
        .map(|error| error.to_string());
    if let Some(message) = &open_error {
        tracing::warn!(%message, "could not open the default browser for Google sign-in");
    }

    let request = FlowRequest {
        id: id.clone(),
        listener,
        expected_state: state_value,
        verifier,
        redirect_uri,
        client,
        endpoints,
        purpose,
    };
    let state_copy = state.clone();
    tokio::spawn(async move {
        run_flow(state_copy, request, cancel).await;
    });

    let mut current = state.google.get(&id).unwrap_or(view);
    current.open_error = open_error;
    Ok(current)
}

pub fn flow_view(state: &AppState, id: &str) -> Result<FlowView> {
    state
        .google
        .get(id)
        .ok_or_else(|| KaalError::NotFound("Google sign-in attempt".into()))
}

pub fn cancel_flow(state: &AppState, id: &str) -> Result<FlowView> {
    state
        .google
        .cancel(id)
        .ok_or_else(|| KaalError::NotFound("Google sign-in attempt".into()))
}

struct FlowRequest {
    id: String,
    listener: LoopbackCallback,
    expected_state: String,
    verifier: String,
    redirect_uri: String,
    client: GoogleClient,
    endpoints: Endpoints,
    purpose: Purpose,
}

enum FlowFailure {
    Cancelled(String),
    TimedOut(String),
    Failed(String),
}

impl From<KaalError> for FlowFailure {
    fn from(error: KaalError) -> Self {
        match error {
            KaalError::Cancelled => Self::Cancelled("Sign-in was cancelled.".into()),
            KaalError::Timeout(_) => Self::TimedOut(
                "Google sign-in was not completed in time. Start the connection again.".into(),
            ),
            other => Self::Failed(other.to_string()),
        }
    }
}

async fn run_flow(state: Arc<AppState>, request: FlowRequest, cancel: CancellationToken) {
    let id = request.id.clone();
    let outcome = execute_flow(&state, request, cancel).await;
    match outcome {
        Ok(account) => {
            let services = account
                .services()
                .iter()
                .map(|service| service.as_str().to_string())
                .collect();
            state.google.finish(
                &id,
                FlowOutcome::Succeeded {
                    email: account.email,
                    services,
                },
            );
        }
        Err(FlowFailure::Cancelled(message)) => {
            state.google.finish(&id, FlowOutcome::Cancelled(message));
        }
        Err(FlowFailure::TimedOut(message)) => {
            state.google.finish(&id, FlowOutcome::TimedOut(message));
        }
        Err(FlowFailure::Failed(message)) => {
            state.google.finish(&id, FlowOutcome::Failed(message));
        }
    }
}

async fn execute_flow(
    state: &Arc<AppState>,
    request: FlowRequest,
    cancel: CancellationToken,
) -> std::result::Result<GoogleAccount, FlowFailure> {
    let timeout = state.google.timeout();
    let callback_result = request
        .listener
        .wait_for_code(&request.expected_state, cancel, timeout)
        .await
        .map_err(FlowFailure::from)?;
    let code = match callback_result {
        CallbackResult::Code(code) => code,
        CallbackResult::Denied(reason) => {
            return Err(FlowFailure::Cancelled(format!(
                "Google reported that the sign-in was declined ({reason})."
            )));
        }
    };
    let grant = exchange_code(
        &state.http,
        &request.endpoints,
        &request.client,
        &code,
        &request.redirect_uri,
        &request.verifier,
    )
    .await
    .map_err(FlowFailure::from)?;
    let refresh_token = grant.refresh_token.clone().ok_or_else(|| {
        FlowFailure::Failed(
            "Google returned no refresh token. Revoke KAAL's access at \
             https://myaccount.google.com/permissions and connect again."
                .into(),
        )
    })?;
    let identity = fetch_identity(&state.http, &request.endpoints, &grant.access_token)
        .await
        .map_err(FlowFailure::from)?;
    let credential = OAuthCredential {
        client_id: request.client.client_id.clone(),
        client_secret: request.client.client_secret.clone().unwrap_or_default(),
        refresh_token,
        authorize_url: Some(request.endpoints.authorize.clone()),
    };
    let scopes = if grant.scopes.is_empty() {
        let mut scopes = scopes_for(&request.purpose.services());
        if let Some(account) = GoogleAccount::load(&state.db)
            .await
            .map_err(FlowFailure::from)?
        {
            for scope in account.scopes {
                if !scopes.iter().any(|existing| existing == &scope) {
                    scopes.push(scope);
                }
            }
        }
        scopes
    } else {
        grant.scopes
    };
    persist_authorization(state, &identity, &credential, &scopes, &request.purpose)
        .await
        .map_err(FlowFailure::from)
}

// ---------------------------------------------------------------------------
// Persistence
// ---------------------------------------------------------------------------

/// Store the verified account and the credentials its authorized services use.
pub async fn persist_authorization(
    state: &Arc<AppState>,
    identity: &GoogleIdentity,
    credential: &OAuthCredential,
    granted_scopes: &[String],
    purpose: &Purpose,
) -> Result<GoogleAccount> {
    let credential_json = serde_json::to_string(credential).map_err(|error| {
        KaalError::Internal(format!("cannot encode the Google credential: {error}"))
    })?;
    state.vault.set(ACCOUNT_VAULT_KEY, &credential_json)?;

    let previous = GoogleAccount::load(&state.db).await?;
    let same_account = previous
        .as_ref()
        .is_some_and(|account| account.sub == identity.sub);
    let mut scopes: Vec<String> = if same_account {
        previous
            .as_ref()
            .map(|account| account.scopes.clone())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    for scope in granted_scopes
        .iter()
        .map(|scope| scope.trim())
        .filter(|scope| !scope.is_empty())
    {
        push_unique(&mut scopes, scope);
    }
    for service in purpose.services() {
        push_unique(&mut scopes, service.scope());
    }
    for scope in IDENTITY_SCOPES {
        push_unique(&mut scopes, scope);
    }

    let now = Utc::now();
    let account = GoogleAccount {
        email: identity.email.clone(),
        sub: identity.sub.clone(),
        name: identity.name.clone(),
        picture: identity.picture.clone(),
        client_id: credential.client_id.clone(),
        scopes,
        connected_at: if same_account {
            previous
                .as_ref()
                .map(|account| account.connected_at)
                .unwrap_or(now)
        } else {
            now
        },
        checked_at: now,
        last_error: None,
    };
    account.save(&state.db).await?;

    for service in account.services() {
        let integration =
            ensure_service_integration(state, service, &account, &credential_json).await?;
        state.emit(kaal_core::KaalEvent::IntegrationStatus {
            integration_id: integration.id,
            connected: integration.connected,
            detail: integration.last_error.clone(),
        });
    }
    // A different Google account, or a narrowed grant, must not keep exposing a
    // service's tools under the old consent.
    for service in GoogleService::ALL {
        if !account.has_service(service) {
            if let Some(existing) = find_integration(state, service.kind()).await? {
                if existing.settings.contains_key("granted_scopes") {
                    revoke_service(state, service).await?;
                }
            }
        }
    }

    state
        .audit
        .record(audit::entry(
            "google.account.connected",
            PermissionCategory::SecretAccess,
            Some(account.email.clone()),
            "success",
            Some(format!("granted scopes: {}", account.scopes.join(" "))),
        ))
        .await;
    Ok(account)
}

async fn find_integration(
    state: &Arc<AppState>,
    kind: IntegrationKind,
) -> Result<Option<kaal_core::IntegrationConfig>> {
    Ok(state
        .db
        .list_integrations()
        .await?
        .into_iter()
        .find(|config| config.kind == kind))
}

async fn ensure_service_integration(
    state: &Arc<AppState>,
    service: GoogleService,
    account: &GoogleAccount,
    credential_json: &str,
) -> Result<kaal_core::IntegrationConfig> {
    let kind = service.kind();
    let existing = find_integration(state, kind).await?;
    let id = existing
        .as_ref()
        .map(|config| config.id)
        .unwrap_or_else(kaal_core::IntegrationId::new);
    let key = existing
        .as_ref()
        .and_then(|config| config.credential_key.clone())
        .unwrap_or_else(|| format!("{SERVICE_VAULT_PREFIX}{}", kind.as_str()));
    state.vault.set(&key, credential_json)?;

    let mut settings = BTreeMap::new();
    settings.insert("client_id".to_string(), account.client_id.clone());
    settings.insert("granted_scopes".to_string(), account.scopes.join(" "));
    settings.insert("account_email".to_string(), account.email.clone());
    settings.insert("oauth_provider".to_string(), "google".to_string());
    if let Some(previous) = existing.as_ref() {
        for key in ["calendar_id", "spreadsheet_id"] {
            if let Some(value) = previous.settings.get(key) {
                settings.insert(key.to_string(), value.clone());
            }
        }
    }

    let now = Utc::now();
    let mut config = kaal_core::IntegrationConfig {
        id,
        kind,
        display_name: existing
            .as_ref()
            .map(|config| config.display_name.clone())
            .unwrap_or_else(|| kind.display_name().to_string()),
        settings,
        credential_key: Some(key),
        enabled: existing
            .as_ref()
            .map(|config| config.enabled)
            .unwrap_or(true),
        connected: false,
        last_checked_at: None,
        last_error: None,
        created_at: existing
            .as_ref()
            .map(|config| config.created_at)
            .unwrap_or(now),
        updated_at: now,
    };
    crate::routes::verify_and_record_state(state, &mut config).await;
    state.db.upsert_integration(&config).await?;
    Ok(config)
}

/// Drop a service's credential and tools without touching the account.
async fn revoke_service(state: &Arc<AppState>, service: GoogleService) -> Result<()> {
    let kind = service.kind();
    if let Some(mut config) = find_integration(state, kind).await? {
        if let Some(key) = config.credential_key.clone() {
            state.vault.delete(&key)?;
        }
        config.settings.remove("granted_scopes");
        config.settings.remove("account_email");
        config.connected = false;
        config.last_error = None;
        config.last_checked_at = Some(Utc::now());
        config.updated_at = Utc::now();
        state.unregister_integration_tools(kind);
        state.db.upsert_integration(&config).await?;
        state.emit(kaal_core::KaalEvent::IntegrationStatus {
            integration_id: config.id,
            connected: false,
            detail: None,
        });
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionView {
    pub scope: String,
    pub label: String,
    pub granted: bool,
    pub service: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceView {
    pub kind: String,
    pub name: String,
    pub description: String,
    pub scopes: Vec<String>,
    pub authorized: bool,
    pub connected: bool,
    pub status: String,
    pub actions: Vec<String>,
    pub integration_id: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub configured: bool,
    pub client_id: Option<String>,
    pub client_source: Option<String>,
    pub has_client_secret: bool,
    pub config_error: Option<String>,
    pub connected: bool,
    pub status: String,
    pub email: Option<String>,
    pub name: Option<String>,
    pub picture: Option<String>,
    pub scopes: Vec<String>,
    pub permissions: Vec<PermissionView>,
    pub services: Vec<ServiceView>,
    pub connected_at: Option<DateTime<Utc>>,
    pub checked_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub permissions_url: String,
}

/// The Integrations screen's view of the Google account. No secret ever enters
/// this structure.
pub async fn account_view(state: &Arc<AppState>) -> Result<AccountView> {
    let client = client_view(state).await;
    let account = GoogleAccount::load(&state.db).await?;
    let integrations = state.db.list_integrations().await?;

    let connected = match &account {
        Some(_) => state.vault.get(ACCOUNT_VAULT_KEY)?.is_some(),
        None => false,
    };
    let status = match (&account, connected) {
        (Some(account), true) => match account.last_error.as_deref() {
            Some(error) if is_reauthorisation_error(error) => "expired",
            Some(_) => "error",
            None => "connected",
        },
        _ => "disconnected",
    };

    let granted: Vec<String> = account
        .as_ref()
        .map(|account| account.scopes.clone())
        .unwrap_or_else(|| IDENTITY_SCOPES.iter().map(|s| s.to_string()).collect());
    let mut permissions: Vec<PermissionView> = IDENTITY_SCOPES
        .iter()
        .map(|scope| PermissionView {
            scope: (*scope).to_string(),
            label: scope_label(scope),
            granted: connected,
            service: None,
        })
        .collect();
    for service in GoogleService::ALL {
        permissions.push(PermissionView {
            scope: service.scope().to_string(),
            label: service.permission_label().to_string(),
            granted: account
                .as_ref()
                .map(|account| account.has_service(service))
                .unwrap_or(false),
            service: Some(service.as_str().to_string()),
        });
    }

    let services = GoogleService::ALL
        .into_iter()
        .map(|service| {
            let integration = integrations
                .iter()
                .find(|config| config.kind == service.kind());
            let authorized = account
                .as_ref()
                .map(|account| account.has_service(service))
                .unwrap_or(false);
            let status = match integration {
                Some(config) if authorized => crate::routes::integration_status(config).to_string(),
                _ if authorized => "authorized".to_string(),
                _ => "not_authorized".to_string(),
            };
            ServiceView {
                kind: service.as_str().to_string(),
                name: service.display_name().to_string(),
                description: service.permission_label().to_string(),
                scopes: vec![service.scope().to_string()],
                authorized,
                connected: integration.map(|config| config.connected).unwrap_or(false),
                status,
                actions: integration
                    .map(|config| {
                        crate::routes::action_names(config.kind)
                            .into_iter()
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default(),
                integration_id: integration.map(|config| config.id.as_uuid().to_string()),
                last_error: integration.and_then(|config| config.last_error.clone()),
            }
        })
        .collect();

    Ok(AccountView {
        configured: client.configured,
        client_id: client.client_id,
        client_source: client.source,
        has_client_secret: client.has_secret,
        config_error: client.error,
        connected,
        status: status.to_string(),
        email: account.as_ref().map(|account| account.email.clone()),
        name: account.as_ref().and_then(|account| account.name.clone()),
        picture: account.as_ref().and_then(|account| account.picture.clone()),
        scopes: granted,
        permissions,
        services,
        connected_at: account.as_ref().map(|account| account.connected_at),
        checked_at: account.as_ref().map(|account| account.checked_at),
        last_error: account
            .as_ref()
            .and_then(|account| account.last_error.clone()),
        permissions_url: PERMISSIONS_URL.to_string(),
    })
}

fn is_reauthorisation_error(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("re-authorise")
        || lower.contains("re-authorize")
        || lower.contains("invalid_grant")
}

// ---------------------------------------------------------------------------
// Refresh, revocation and disconnect
// ---------------------------------------------------------------------------

fn load_credential(state: &AppState, fallback_client_id: &str) -> Result<OAuthCredential> {
    let raw = state.vault.get(ACCOUNT_VAULT_KEY)?.ok_or_else(|| {
        KaalError::Auth("Google is not connected; connect the account first.".into())
    })?;
    Ok(kaal_integrations::oauth::parse_credential(
        &raw,
        fallback_client_id,
        "",
    ))
}

/// Re-verify the account and every authorized service with real API calls.
pub async fn refresh_account(state: &Arc<AppState>) -> Result<AccountView> {
    refresh_with_http(state, state.http.clone()).await
}

/// Same as [`refresh_account`], with an explicit transport for tests.
pub async fn refresh_with_http(
    state: &Arc<AppState>,
    http: Arc<dyn HttpTransport>,
) -> Result<AccountView> {
    let Some(account) = GoogleAccount::load(&state.db).await? else {
        return Err(KaalError::Auth("Google is not connected.".into()));
    };
    let credential = load_credential(state, &account.client_id)?;
    let endpoints = Endpoints::google();
    let outcome = async {
        let access_token = access_token_from(&http, &endpoints, &credential).await?;
        fetch_identity(&http, &endpoints, &access_token).await
    }
    .await;

    match outcome {
        Ok(identity) => {
            let mut account = account;
            account.email = identity.email;
            account.sub = identity.sub;
            account.name = identity.name;
            account.picture = identity.picture;
            account.checked_at = Utc::now();
            account.last_error = None;
            account.save(&state.db).await?;
            for service in account.services() {
                if let Some(mut config) = find_integration(state, service.kind()).await? {
                    crate::routes::verify_and_record_state_with(state, &mut config, http.clone())
                        .await;
                    state.db.upsert_integration(&config).await?;
                    state.emit(kaal_core::KaalEvent::IntegrationStatus {
                        integration_id: config.id,
                        connected: config.connected,
                        detail: config.last_error.clone(),
                    });
                }
            }
            account_view(state).await
        }
        Err(error) => {
            let mut account = account;
            account.checked_at = Utc::now();
            account.last_error = Some(error.to_string());
            account.save(&state.db).await?;
            for service in account.services() {
                if let Some(mut config) = find_integration(state, service.kind()).await? {
                    config.connected = false;
                    config.last_error = Some(error.to_string());
                    config.updated_at = Utc::now();
                    state.unregister_integration_tools(service.kind());
                    state.db.upsert_integration(&config).await?;
                }
            }
            Err(error)
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisconnectReport {
    /// Google confirmed the token was revoked.
    pub revoked: bool,
    pub revoke_error: Option<String>,
    pub services: Vec<String>,
    pub account: AccountView,
}

/// Revoke the grant at Google, delete every stored token and stop the tools.
pub async fn disconnect(state: &Arc<AppState>) -> Result<DisconnectReport> {
    disconnect_with_http(state, state.http.clone()).await
}

/// Same as [`disconnect`], with an explicit transport for tests.
pub async fn disconnect_with_http(
    state: &Arc<AppState>,
    http: Arc<dyn HttpTransport>,
) -> Result<DisconnectReport> {
    let endpoints = Endpoints::google();
    let mut revoked = false;
    let mut revoke_error = None;

    if let Some(raw) = state.vault.get(ACCOUNT_VAULT_KEY)? {
        let credential = kaal_integrations::oauth::parse_credential(&raw, "", "");
        if !credential.refresh_token.is_empty() {
            match revoke_token(&http, &endpoints, &credential.refresh_token).await {
                Ok(()) => revoked = true,
                Err(error) => revoke_error = Some(error.to_string()),
            }
        }
    }

    let mut revoked_services = Vec::new();
    for service in GoogleService::ALL {
        if let Some(config) = find_integration(state, service.kind()).await? {
            if config.credential_key.is_some() || config.settings.contains_key("granted_scopes") {
                revoke_service(state, service).await?;
                revoked_services.push(service.as_str().to_string());
            }
        }
    }
    state.vault.delete(ACCOUNT_VAULT_KEY)?;
    GoogleAccount::clear(&state.db).await?;

    state
        .audit
        .record(audit::entry(
            "google.account.disconnected",
            PermissionCategory::SecretAccess,
            Some("google".into()),
            if revoked { "success" } else { "partial" },
            Some(format!(
                "services: {}; revoke: {}",
                revoked_services.join(", "),
                if revoked {
                    "ok".to_string()
                } else {
                    revoke_error
                        .clone()
                        .unwrap_or_else(|| "not attempted".into())
                }
            )),
        ))
        .await;

    Ok(DisconnectReport {
        revoked,
        revoke_error,
        services: revoked_services,
        account: account_view(state).await?,
    })
}

/// Revoke a refresh token at Google's revocation endpoint.
pub async fn revoke_token(
    http: &Arc<dyn HttpTransport>,
    endpoints: &Endpoints,
    token: &str,
) -> Result<()> {
    let form = encode_form(&[
        ("token".to_string(), token.to_string()),
        ("token_type_hint".to_string(), "refresh_token".to_string()),
    ]);
    let request = HttpRequest {
        method: "POST".into(),
        url: endpoints.revoke.clone(),
        headers: [(
            "content-type".to_string(),
            "application/x-www-form-urlencoded".to_string(),
        )]
        .into_iter()
        .collect(),
        body: Some(Bytes::from(form)),
        timeout: Duration::from_secs(30),
    };
    let response = http.execute(request).await?;
    if response.is_success() {
        return Ok(());
    }
    // Google answers 400 with `invalid_token` when the grant is already gone,
    // which is the outcome the user asked for.
    let body = response.text();
    if body.contains("invalid_token") {
        return Ok(());
    }
    Err(KaalError::Auth(format!(
        "Google did not confirm the revocation ({}): {}",
        response.status,
        provider_message(&body)
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kaal_ai::testing::{MockResponse, MockTransport};
    use kaal_core::IntegrationKind;
    use kaal_security::MemoryCredentialStore;

    const CLIENT_ID: &str = "123-abc.apps.googleusercontent.com";

    fn credential() -> OAuthCredential {
        OAuthCredential {
            client_id: CLIENT_ID.into(),
            client_secret: String::new(),
            refresh_token: "1//refresh-token-value".into(),
            authorize_url: Some(DEFAULT_AUTHORIZE_URL.into()),
        }
    }

    fn identity(email: &str) -> GoogleIdentity {
        GoogleIdentity {
            sub: "sub-1".into(),
            email: email.into(),
            name: Some("KAAL Tester".into()),
            picture: None,
            email_verified: true,
        }
    }

    fn http_mock(responses: Vec<MockResponse>) -> Arc<MockTransport> {
        MockTransport::new(responses)
    }

    async fn state_with(transport: Arc<MockTransport>) -> (Arc<AppState>, tempfile::TempDir) {
        let dir = tempfile::tempdir().expect("tempdir");
        let http: Arc<dyn HttpTransport> = transport;
        // A per-test vault: the OS credential store is machine-wide, so tests
        // must never touch the keys a real installation owns.
        let vault: SharedCredentialStore = Arc::new(MemoryCredentialStore::new());
        let state = AppState::bootstrap_with_services(
            dir.path().to_path_buf(),
            "test-token".into(),
            http,
            vault,
        )
        .await
        .expect("state");
        (state, dir)
    }

    fn tool_names(state: &AppState) -> Vec<String> {
        state
            .tools
            .specs()
            .into_iter()
            .map(|spec| spec.name)
            .collect()
    }

    #[test]
    fn connect_requests_only_the_identity_scopes() {
        let scopes = scopes_for(&[]);
        assert_eq!(scopes, vec!["openid", "email", "profile"]);
    }

    #[test]
    fn each_service_adds_exactly_its_own_scope() {
        let scopes = scopes_for(&[GoogleService::Gmail]);
        assert!(scopes.contains(&"https://www.googleapis.com/auth/gmail.modify".to_string()));
        assert!(!scopes.contains(&"https://www.googleapis.com/auth/calendar".to_string()));
        let both = scopes_for(&[GoogleService::Gmail, GoogleService::GoogleCalendar]);
        assert!(both.contains(&"https://www.googleapis.com/auth/calendar".to_string()));
        assert_eq!(both.len(), 5);
    }

    #[test]
    fn services_map_to_integration_kinds_both_ways() {
        for service in GoogleService::ALL {
            assert_eq!(GoogleService::from_kind(service.kind()), Some(service));
            assert_eq!(GoogleService::parse(service.as_str()), Some(service));
        }
        assert_eq!(GoogleService::parse("gmail"), Some(GoogleService::Gmail));
        assert_eq!(GoogleService::parse("dropbox"), None);
        assert_eq!(GoogleService::from_kind(IntegrationKind::GitHub), None);
    }

    #[test]
    fn authorization_url_carries_pkce_state_and_incremental_consent() {
        let endpoints = Endpoints::google();
        let scopes = scopes_for(&[GoogleService::Gmail]);
        let verifier = random_verifier();
        let challenge = code_challenge(&verifier);
        let url = authorization_url(
            &endpoints,
            CLIENT_ID,
            "http://127.0.0.1:49152/oauth2callback",
            &scopes,
            "state-value",
            &challenge,
            Some("me@example.com"),
        );
        assert!(url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains(&format!("code_challenge={challenge}")));
        assert!(url.contains("state=state-value"));
        assert!(url.contains("access_type=offline"));
        assert!(url.contains("prompt=consent"));
        assert!(url.contains("include_granted_scopes=true"));
        assert!(url.contains("login_hint=me%40example.com"));
        assert!(
            url.contains("scope=openid%20email%20profile%20https%3A%2F%2Fwww.googleapis.com"),
            "{url}"
        );
    }

    #[test]
    fn code_challenge_matches_rfc_7636_appendix_b() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            code_challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn state_and_verifier_are_unguessable_and_unique() {
        let first = random_state();
        let second = random_state();
        assert_ne!(first, second);
        assert_eq!(first.len(), 64);
        assert!(first.chars().all(|character| character.is_ascii_hexdigit()));
        let verifier = random_verifier();
        assert!(
            verifier.len() >= 43,
            "PKCE verifiers need at least 43 chars"
        );
        assert!(!verifier.contains(['+', '/', '=']));
    }

    #[test]
    fn client_id_validation_rejects_obvious_pastes() {
        assert!(validate_client_id(CLIENT_ID).is_ok());
        assert!(validate_client_id("  ").is_err());
        assert!(validate_client_id("abc def.apps.googleusercontent.com").is_err());
        assert!(validate_client_id("123-abc").is_err());
    }

    #[test]
    fn scope_labels_are_human_readable() {
        assert_eq!(
            scope_label("openid"),
            "Basic Google profile (name, email, picture)"
        );
        assert_eq!(
            scope_label("https://www.googleapis.com/auth/calendar"),
            "Google Calendar: read and create events"
        );
        assert_eq!(
            scope_label("https://example.com/custom"),
            "https://example.com/custom"
        );
    }

    #[tokio::test]
    async fn the_client_id_is_resolved_from_file_then_settings() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path().join("kaal.db")).await.unwrap();
        db.migrate().await.unwrap();
        let vault: SharedCredentialStore = Arc::new(MemoryCredentialStore::new());

        let error = resolve_client(&db, &vault, dir.path()).await.unwrap_err();
        assert!(error.to_string().contains("OAuth client id"), "{error}");

        std::fs::create_dir_all(dir.path().join("config")).unwrap();
        std::fs::write(
            dir.path().join("config/google-oauth.json"),
            json!({"client_id": CLIENT_ID, "client_secret": "file-secret"}).to_string(),
        )
        .unwrap();
        let from_file = resolve_client(&db, &vault, dir.path()).await.unwrap();
        assert_eq!(from_file.source, ClientSource::File);
        assert_eq!(from_file.client_secret.as_deref(), Some("file-secret"));

        db.set_setting(
            CLIENT_ID_SETTING_KEY,
            json!("saved.apps.googleusercontent.com"),
        )
        .await
        .unwrap();
        vault.set(CLIENT_SECRET_KEY, "vault-secret").unwrap();
        let saved = resolve_client(&db, &vault, dir.path()).await.unwrap();
        assert_eq!(saved.source, ClientSource::Saved);
        assert_eq!(saved.client_id, "saved.apps.googleusercontent.com");
        assert_eq!(saved.client_secret.as_deref(), Some("vault-secret"));
    }

    #[tokio::test]
    async fn the_client_secret_never_lands_in_sqlite_or_the_view() {
        let (state, _dir) = state_with(http_mock(vec![])).await;
        let view = save_client(&state, CLIENT_ID, Some("super-secret-client-value"))
            .await
            .unwrap();
        assert!(view.configured);
        assert!(view.has_secret);
        assert_eq!(view.client_id.as_deref(), Some(CLIENT_ID));

        let saved = state
            .db
            .get_setting(CLIENT_ID_SETTING_KEY)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(saved.as_str(), Some(CLIENT_ID));
        assert!(!saved.to_string().contains("super-secret-client-value"));
        assert_eq!(
            state
                .vault
                .get(CLIENT_SECRET_KEY)
                .unwrap()
                .unwrap()
                .expose(),
            "super-secret-client-value"
        );
        let rendered = serde_json::to_string(&view).unwrap();
        assert!(!rendered.contains("super-secret-client-value"));
    }

    #[tokio::test]
    async fn exchange_code_sends_the_pkce_verifier_and_reads_the_grant() {
        let transport = http_mock(vec![MockResponse::json(json!({
            "access_token": "at-1",
            "refresh_token": "rt-1",
            "expires_in": 3600,
            "scope": "openid email profile https://www.googleapis.com/auth/gmail.modify"
        }))]);
        let client = GoogleClient {
            client_id: CLIENT_ID.into(),
            client_secret: None,
            source: ClientSource::Saved,
        };
        let http: Arc<dyn HttpTransport> = transport.clone();
        let grant = exchange_code(
            &http,
            &Endpoints::google(),
            &client,
            "4/0Acode",
            "http://127.0.0.1:5000/oauth2callback",
            "verifier-value",
        )
        .await
        .unwrap();
        assert_eq!(grant.access_token, "at-1");
        assert_eq!(grant.refresh_token.as_deref(), Some("rt-1"));
        assert_eq!(grant.scopes.len(), 4);

        let body = transport
            .last_request()
            .and_then(|request| request.body_string())
            .unwrap();
        assert!(body.contains("grant_type=authorization_code"));
        assert!(body.contains("code=4%2F0Acode"));
        assert!(body.contains("code_verifier=verifier-value"));
        assert!(body.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A5000%2Foauth2callback"));
        assert!(!body.contains("client_secret"));
    }

    #[tokio::test]
    async fn exchange_code_includes_a_client_secret_only_when_configured() {
        let transport = http_mock(vec![MockResponse::json(json!({
            "access_token": "at-1",
            "refresh_token": "rt-1"
        }))]);
        let client = GoogleClient {
            client_id: CLIENT_ID.into(),
            client_secret: Some("web-client-secret".into()),
            source: ClientSource::Saved,
        };
        let http: Arc<dyn HttpTransport> = transport.clone();
        exchange_code(
            &http,
            &Endpoints::google(),
            &client,
            "code",
            "http://127.0.0.1:1/oauth2callback",
            "verifier",
        )
        .await
        .unwrap();
        let body = transport
            .last_request()
            .and_then(|request| request.body_string())
            .unwrap();
        assert!(body.contains("client_secret=web-client-secret"));
    }

    #[tokio::test]
    async fn a_rejected_exchange_stays_actionable() {
        let transport = http_mock(vec![MockResponse::raw(
            400,
            "{\"error\":\"invalid_grant\",\"error_description\":\"Bad Request\"}",
        )]);
        let client = GoogleClient {
            client_id: CLIENT_ID.into(),
            client_secret: None,
            source: ClientSource::Saved,
        };
        let http: Arc<dyn HttpTransport> = transport;
        let error = exchange_code(
            &http,
            &Endpoints::google(),
            &client,
            "code",
            "http://127.0.0.1:1/oauth2callback",
            "verifier",
        )
        .await
        .unwrap_err();
        assert!(matches!(error, KaalError::Auth(_)));
        assert!(error.to_string().contains("invalid_grant"));
    }

    #[tokio::test]
    async fn identity_requires_a_verified_email() {
        let verified = http_mock(vec![MockResponse::json(json!({
            "sub": "sub-1",
            "email": "me@example.com",
            "email_verified": true,
            "name": "Me"
        }))]);
        let http: Arc<dyn HttpTransport> = verified;
        let identity = fetch_identity(&http, &Endpoints::google(), "at")
            .await
            .unwrap();
        assert_eq!(identity.email, "me@example.com");

        let unverified = http_mock(vec![MockResponse::json(json!({
            "sub": "sub-1",
            "email": "me@example.com",
            "email_verified": false
        }))]);
        let http: Arc<dyn HttpTransport> = unverified;
        let error = fetch_identity(&http, &Endpoints::google(), "at")
            .await
            .unwrap_err();
        assert!(error.to_string().contains("not verified"), "{error}");

        let missing_sub = http_mock(vec![MockResponse::json(json!({
            "email": "me@example.com",
            "email_verified": true
        }))]);
        let http: Arc<dyn HttpTransport> = missing_sub;
        assert!(
            fetch_identity(&http, &Endpoints::google(), "at")
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn persist_stores_the_token_in_the_vault_and_metadata_in_sqlite() {
        let transport = http_mock(vec![
            MockResponse::json(json!({"access_token": "at-1", "expires_in": 3600})),
            MockResponse::json(json!({"emailAddress": "me@example.com"})),
        ]);
        let (state, _dir) = state_with(transport).await;

        let account = persist_authorization(
            &state,
            &identity("me@example.com"),
            &credential(),
            &scopes_for(&[GoogleService::Gmail]),
            &Purpose::Connect {
                services: vec![GoogleService::Gmail],
            },
        )
        .await
        .unwrap();
        assert_eq!(account.email, "me@example.com");
        assert!(account.has_service(GoogleService::Gmail));
        assert!(!account.has_service(GoogleService::GoogleCalendar));

        let stored = state.vault.get(ACCOUNT_VAULT_KEY).unwrap().unwrap();
        assert!(stored.expose().contains("1//refresh-token-value"));

        let metadata = state
            .db
            .get_setting(ACCOUNT_SETTING_KEY)
            .await
            .unwrap()
            .unwrap()
            .to_string();
        assert!(metadata.contains("me@example.com"));
        assert!(!metadata.contains("refresh-token-value"), "{metadata}");

        let integrations = state.db.list_integrations().await.unwrap();
        let gmail = integrations
            .iter()
            .find(|config| config.kind == IntegrationKind::Gmail)
            .expect("gmail integration");
        assert!(gmail.connected);
        assert_eq!(
            gmail.settings.get("account_email").unwrap(),
            "me@example.com"
        );
        assert!(
            gmail
                .settings
                .get("granted_scopes")
                .unwrap()
                .contains("gmail.modify")
        );
        assert!(!gmail.settings.contains_key("client_secret"));
        let service_credential = state
            .vault
            .get(gmail.credential_key.as_deref().unwrap())
            .unwrap()
            .unwrap();
        assert!(
            service_credential
                .expose()
                .contains("1//refresh-token-value")
        );

        assert!(
            tool_names(&state)
                .iter()
                .any(|name| name == "integration.gmail.list_messages")
        );
        let view = account_view(&state).await.unwrap();
        assert!(view.connected);
        assert_eq!(view.status, "connected");
        assert_eq!(view.email.as_deref(), Some("me@example.com"));
        assert!(
            view.services
                .iter()
                .any(|service| service.kind == "gmail" && service.connected)
        );
        let rendered = serde_json::to_string(&view).unwrap();
        assert!(!rendered.contains("refresh-token-value"), "{rendered}");
        assert!(!rendered.contains("client_secret"), "{rendered}");
    }

    #[tokio::test]
    async fn an_identity_only_connection_exposes_no_service_tools() {
        let (state, _dir) = state_with(http_mock(vec![])).await;
        let account = persist_authorization(
            &state,
            &identity("me@example.com"),
            &credential(),
            &scopes_for(&[]),
            &Purpose::Connect { services: vec![] },
        )
        .await
        .unwrap();
        assert!(account.services().is_empty());
        assert!(state.db.list_integrations().await.unwrap().is_empty());
        assert!(
            !tool_names(&state)
                .iter()
                .any(|name| name.starts_with("integration.gmail"))
        );
    }

    #[tokio::test]
    async fn reconnecting_the_same_account_keeps_its_scopes() {
        let transport = http_mock(vec![
            MockResponse::json(json!({"access_token": "at-1", "expires_in": 3600})),
            MockResponse::json(json!({"emailAddress": "me@example.com"})),
        ]);
        let (state, _dir) = state_with(transport).await;
        persist_authorization(
            &state,
            &identity("me@example.com"),
            &credential(),
            &scopes_for(&[GoogleService::Gmail]),
            &Purpose::AuthorizeService(GoogleService::Gmail),
        )
        .await
        .unwrap();
        let second = persist_authorization(
            &state,
            &identity("me@example.com"),
            &credential(),
            &IDENTITY_SCOPES
                .iter()
                .map(|scope| scope.to_string())
                .collect::<Vec<_>>(),
            &Purpose::Connect { services: vec![] },
        )
        .await
        .unwrap();
        assert!(second.has_service(GoogleService::Gmail));
    }

    #[tokio::test]
    async fn a_different_google_account_clears_the_previous_services() {
        let transport = http_mock(vec![
            MockResponse::json(json!({"access_token": "at-1", "expires_in": 3600})),
            MockResponse::json(json!({"emailAddress": "me@example.com"})),
        ]);
        let (state, _dir) = state_with(transport).await;
        persist_authorization(
            &state,
            &identity("first@example.com"),
            &credential(),
            &scopes_for(&[GoogleService::Gmail]),
            &Purpose::Connect {
                services: vec![GoogleService::Gmail],
            },
        )
        .await
        .unwrap();
        assert!(
            tool_names(&state)
                .iter()
                .any(|name| name.starts_with("integration.gmail"))
        );

        let other = GoogleIdentity {
            sub: "sub-2".into(),
            email: "second@example.com".into(),
            ..identity("second@example.com")
        };
        let account = persist_authorization(
            &state,
            &other,
            &credential(),
            &scopes_for(&[]),
            &Purpose::Connect { services: vec![] },
        )
        .await
        .unwrap();
        assert_eq!(account.email, "second@example.com");
        assert!(account.services().is_empty());
        assert!(
            !tool_names(&state)
                .iter()
                .any(|name| name.starts_with("integration.gmail")),
            "the previous account's tools must be gone"
        );
        let gmail = state
            .db
            .list_integrations()
            .await
            .unwrap()
            .into_iter()
            .find(|config| config.kind == IntegrationKind::Gmail)
            .unwrap();
        assert!(!gmail.connected);
        assert!(!gmail.settings.contains_key("granted_scopes"));
    }

    #[tokio::test]
    async fn refresh_verifies_the_account_and_its_services() {
        let connect_transport = http_mock(vec![
            MockResponse::json(json!({"access_token": "at-1", "expires_in": 3600})),
            MockResponse::json(json!({"emailAddress": "me@example.com"})),
        ]);
        let (state, _dir) = state_with(connect_transport).await;
        persist_authorization(
            &state,
            &identity("me@example.com"),
            &credential(),
            &scopes_for(&[GoogleService::Gmail]),
            &Purpose::Connect {
                services: vec![GoogleService::Gmail],
            },
        )
        .await
        .unwrap();

        // A fresh access token, a refreshed identity, then the Gmail profile.
        let transport = MockTransport::new(vec![
            MockResponse::json(json!({"access_token": "at-2", "expires_in": 3600})),
            MockResponse::json(json!({
                "sub": "sub-1", "email": "me@example.com", "email_verified": true, "name": "Me"
            })),
            // The re-verification builds a fresh connector: refresh, then profile.
            MockResponse::json(json!({"access_token": "at-3", "expires_in": 3600})),
            MockResponse::json(json!({"emailAddress": "me@example.com"})),
        ]);
        let view = refresh_account_with(&state, transport.clone())
            .await
            .unwrap();
        assert_eq!(view.status, "connected");
        assert_eq!(view.email.as_deref(), Some("me@example.com"));
        let urls: Vec<String> = transport.requests().iter().map(|r| r.url.clone()).collect();
        assert_eq!(urls[0], "https://oauth2.googleapis.com/token");
        assert_eq!(urls[1], "https://openidconnect.googleapis.com/v1/userinfo");
        assert_eq!(urls[2], "https://oauth2.googleapis.com/token");
        assert!(urls[3].contains("/gmail/v1/users/me/profile"));
    }

    #[tokio::test]
    async fn a_failed_refresh_marks_the_account_and_stops_the_tools() {
        let connect_transport = http_mock(vec![
            MockResponse::json(json!({"access_token": "at-1", "expires_in": 3600})),
            MockResponse::json(json!({"emailAddress": "me@example.com"})),
        ]);
        let (state, _dir) = state_with(connect_transport).await;
        persist_authorization(
            &state,
            &identity("me@example.com"),
            &credential(),
            &scopes_for(&[GoogleService::Gmail]),
            &Purpose::Connect {
                services: vec![GoogleService::Gmail],
            },
        )
        .await
        .unwrap();

        let transport = http_mock(vec![MockResponse::raw(
            400,
            "{\"error\":\"invalid_grant\"}",
        )]);
        let error = refresh_account_with(&state, transport).await.unwrap_err();
        assert!(error.to_string().contains("Re-authorise"), "{error}");

        let account = GoogleAccount::load(&state.db).await.unwrap().unwrap();
        assert!(account.last_error.is_some());
        assert!(
            !tool_names(&state)
                .iter()
                .any(|name| name.starts_with("integration.gmail")),
            "a broken grant must not leave callable tools behind"
        );
        let view = account_view(&state).await.unwrap();
        assert_eq!(view.status, "expired");
    }

    #[tokio::test]
    async fn disconnect_revokes_the_grant_and_deletes_every_secret() {
        let connect_transport = http_mock(vec![
            MockResponse::json(json!({"access_token": "at-1", "expires_in": 3600})),
            MockResponse::json(json!({"emailAddress": "me@example.com"})),
        ]);
        let (state, _dir) = state_with(connect_transport).await;
        persist_authorization(
            &state,
            &identity("me@example.com"),
            &credential(),
            &scopes_for(&[GoogleService::Gmail]),
            &Purpose::Connect {
                services: vec![GoogleService::Gmail],
            },
        )
        .await
        .unwrap();

        let transport = http_mock(vec![MockResponse::raw(200, "")]);
        let report = disconnect_with(&state, transport.clone()).await.unwrap();
        assert!(report.revoked);
        assert!(report.revoke_error.is_none());
        assert_eq!(report.services, vec!["gmail".to_string()]);

        let body = transport
            .last_request()
            .and_then(|request| request.body_string())
            .unwrap();
        assert!(body.contains("token=1%2F%2Frefresh-token-value"));
        assert_eq!(
            transport.last_request().unwrap().url,
            "https://oauth2.googleapis.com/revoke"
        );

        assert!(state.vault.get(ACCOUNT_VAULT_KEY).unwrap().is_none());
        assert!(GoogleAccount::load(&state.db).await.unwrap().is_none());
        assert!(!report.account.connected);
        assert_eq!(report.account.status, "disconnected");
        let gmail = state
            .db
            .list_integrations()
            .await
            .unwrap()
            .into_iter()
            .find(|config| config.kind == IntegrationKind::Gmail)
            .unwrap();
        assert!(!gmail.connected);
        assert!(
            state
                .vault
                .get(gmail.credential_key.as_deref().unwrap())
                .unwrap()
                .is_none()
        );
        assert!(
            !tool_names(&state)
                .iter()
                .any(|name| name.starts_with("integration.gmail"))
        );
    }

    #[tokio::test]
    async fn disconnecting_survives_a_provider_that_already_forgot_the_token() {
        let connect_transport = http_mock(vec![MockResponse::json(
            json!({"emailAddress": "me@example.com"}),
        )]);
        let (state, _dir) = state_with(connect_transport).await;
        persist_authorization(
            &state,
            &identity("me@example.com"),
            &credential(),
            &scopes_for(&[]),
            &Purpose::Connect { services: vec![] },
        )
        .await
        .unwrap();

        let transport = http_mock(vec![MockResponse::raw(
            400,
            "{\"error\":\"invalid_token\"}",
        )]);
        let report = disconnect_with(&state, transport).await.unwrap();
        assert!(
            report.revoked,
            "an already-revoked token is the desired state"
        );
        assert!(GoogleAccount::load(&state.db).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn a_failed_revocation_is_reported_but_clears_local_state() {
        let connect_transport = http_mock(vec![MockResponse::json(
            json!({"emailAddress": "me@example.com"}),
        )]);
        let (state, _dir) = state_with(connect_transport).await;
        persist_authorization(
            &state,
            &identity("me@example.com"),
            &credential(),
            &scopes_for(&[]),
            &Purpose::Connect { services: vec![] },
        )
        .await
        .unwrap();

        let transport = http_mock(vec![MockResponse::raw(500, "server error")]);
        let report = disconnect_with(&state, transport).await.unwrap();
        assert!(!report.revoked);
        assert!(report.revoke_error.unwrap().contains("did not confirm"));
        assert!(GoogleAccount::load(&state.db).await.unwrap().is_none());
        assert!(state.vault.get(ACCOUNT_VAULT_KEY).unwrap().is_none());
    }

    #[test]
    fn flows_are_tracked_and_cancelled_once() {
        let flows = GoogleFlows::new();
        let view = FlowView {
            id: "flow-1".into(),
            status: "pending".into(),
            purpose: "Connect".into(),
            email: None,
            services: vec![],
            error: None,
            open_error: None,
            auth_url: "https://accounts.google.com/x".into(),
            redirect_uri: "http://127.0.0.1:1/oauth2callback".into(),
            started_at: Utc::now(),
        };
        flows.insert(view, CancellationToken::new());
        assert!(flows.get("flow-1").is_some());
        let cancelled = flows.cancel("flow-1").unwrap();
        assert_eq!(cancelled.status, "cancelled");
        assert_eq!(flows.get("flow-1").unwrap().status, "cancelled");
        assert!(flows.get("missing").is_none());
    }

    /// Run the account refresh with a deterministic transport.
    async fn refresh_account_with(
        state: &Arc<AppState>,
        transport: Arc<MockTransport>,
    ) -> Result<AccountView> {
        let http: Arc<dyn HttpTransport> = transport;
        refresh_with_http(state, http).await
    }

    /// Run the disconnect with a deterministic transport.
    async fn disconnect_with(
        state: &Arc<AppState>,
        transport: Arc<MockTransport>,
    ) -> Result<DisconnectReport> {
        let http: Arc<dyn HttpTransport> = transport;
        disconnect_with_http(state, http).await
    }
}
