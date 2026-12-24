//! OAuth 2.0 authorization-code flow for Google Workspace, OneDrive and
//! Dropbox.
//!
//! The desktop app is the only client, so the redirect URI is a loopback
//! address served by this same process. A pending authorization is held in
//! memory for ten minutes, keyed by an unguessable `state` value that is also
//! the only credential the public callback route accepts.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use bytes::Bytes;
use kaal_core::{HttpRequest, HttpTransport, IntegrationKind, KaalError, Result};
use parking_lot::RwLock;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::state::AppState;

const STATE_TTL: Duration = Duration::from_secs(600);

/// Provider endpoints and quirks.
struct Provider {
    authorize_url: &'static str,
    token_url: &'static str,
    scopes: &'static [&'static str],
    extra_authorize: &'static [(&'static str, &'static str)],
    extra_token: &'static [(&'static str, &'static str)],
}

fn provider(kind: IntegrationKind) -> Option<Provider> {
    Some(match kind {
        // Google is deliberately absent: it must be authorised in the user's
        // default browser (`crate::google_oauth`), never in an embedded window.
        IntegrationKind::OneDrive => Provider {
            authorize_url: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
            token_url: "https://login.microsoftonline.com/common/oauth2/v2.0/token",
            scopes: &["Files.ReadWrite", "User.Read", "offline_access"],
            extra_authorize: &[("prompt", "select_account")],
            extra_token: &[(
                "scope",
                "https://graph.microsoft.com/.default offline_access",
            )],
        },
        IntegrationKind::Dropbox => Provider {
            authorize_url: "https://www.dropbox.com/oauth2/authorize",
            token_url: "https://api.dropboxapi.com/oauth2/token",
            scopes: &["files.content.write", "files.metadata.read"],
            extra_authorize: &[("token_access_type", "offline")],
            extra_token: &[],
        },
        _ => return None,
    })
}

/// True when this kind can be connected with a browser sign-in.
pub fn supports(kind: IntegrationKind) -> bool {
    provider(kind).is_some()
}

#[derive(Debug, Clone)]
pub struct PendingFlow {
    pub kind: IntegrationKind,
    client_id: String,
    client_secret: String,
    redirect_uri: String,
    verifier: String,
    settings: std::collections::BTreeMap<String, String>,
    created: Instant,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartedFlow {
    pub url: String,
    pub state: String,
    pub redirect_uri: String,
}

#[derive(Default)]
pub struct OAuthBroker {
    pending: RwLock<HashMap<String, PendingFlow>>,
}

impl OAuthBroker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Build the authorization URL and remember the flow.
    pub fn start(
        &self,
        kind: IntegrationKind,
        client_id: &str,
        client_secret: &str,
        redirect_uri: &str,
    ) -> Result<StartedFlow> {
        self.start_with_settings(
            kind,
            client_id,
            client_secret,
            redirect_uri,
            Default::default(),
        )
    }

    pub fn start_with_settings(
        &self,
        kind: IntegrationKind,
        client_id: &str,
        client_secret: &str,
        redirect_uri: &str,
        settings: std::collections::BTreeMap<String, String>,
    ) -> Result<StartedFlow> {
        if crate::google_oauth::GoogleService::from_kind(kind).is_some() {
            return Err(KaalError::Config(format!(
                "{} connects through the native Google sign-in: use Settings → Integrations → \
                 Google account so the consent page opens in your default browser.",
                kind.display_name()
            )));
        }
        let provider = provider(kind).ok_or_else(|| {
            KaalError::Config(format!(
                "{} does not use a browser sign-in; connect it with a token",
                kind.display_name()
            ))
        })?;
        let client_id = client_id.trim();
        let client_secret = client_secret.trim();
        let redirect_uri = redirect_uri.trim();
        if crate::google_oauth::GoogleService::from_kind(kind).is_some() {
            return Err(KaalError::Config(format!(
                "{} connects through the native Google sign-in: use Settings → Integrations →                  Google account so the consent page opens in your default browser.",
                kind.display_name()
            )));
        }
        if client_id.is_empty() {
            return Err(KaalError::InvalidInput(
                "an OAuth client id is required for the sign-in flow".into(),
            ));
        }
        if client_secret.is_empty() {
            return Err(KaalError::InvalidInput(
                "an OAuth client secret is required for the sign-in flow".into(),
            ));
        }
        if !(redirect_uri.starts_with("http://127.0.0.1:")
            || redirect_uri.starts_with("http://localhost:"))
        {
            return Err(KaalError::InvalidInput(
                "the redirect URI must point at this machine (http://127.0.0.1:PORT/...)".into(),
            ));
        }

        let state = random_state();
        let verifier = random_verifier();
        let challenge = code_challenge(&verifier);

        let mut url = format!("{}?response_type=code", provider.authorize_url);
        url.push_str(&format!("&client_id={}", encode(client_id)));
        url.push_str(&format!("&redirect_uri={}", encode(redirect_uri)));
        url.push_str(&format!("&scope={}", encode(&provider.scopes.join(" "))));
        url.push_str(&format!("&state={}", encode(&state)));
        url.push_str(&format!(
            "&code_challenge={challenge}&code_challenge_method=S256"
        ));
        for (key, value) in provider.extra_authorize {
            url.push_str(&format!("&{}={}", encode(key), encode(value)));
        }

        let mut pending = self.pending.write();
        pending.retain(|_, flow| flow.created.elapsed() < STATE_TTL);
        pending.insert(
            state.clone(),
            PendingFlow {
                kind,
                client_id: client_id.to_string(),
                client_secret: client_secret.to_string(),
                redirect_uri: redirect_uri.to_string(),
                verifier,
                settings,
                created: Instant::now(),
            },
        );
        Ok(StartedFlow {
            url,
            state,
            redirect_uri: redirect_uri.to_string(),
        })
    }

    /// Consume a pending flow. Single use, so a replayed callback cannot run twice.
    fn take(&self, state: &str) -> Option<PendingFlow> {
        let mut pending = self.pending.write();
        let flow = pending.remove(state)?;
        if flow.created.elapsed() >= STATE_TTL {
            return None;
        }
        Some(flow)
    }
}

/// Outcome of a completed authorization, ready to persist.
pub struct CompletedFlow {
    pub kind: IntegrationKind,
    pub display_name: String,
    pub credential_json: String,
    pub client_id: String,
    pub settings: std::collections::BTreeMap<String, String>,
}

/// Exchange the authorization code and store the refresh token.
pub async fn complete(
    broker: &OAuthBroker,
    http: Arc<dyn HttpTransport>,
    state: &str,
    code: Option<&str>,
    provider_error: Option<&str>,
) -> Result<CompletedFlow> {
    let flow = broker.take(state).ok_or_else(|| {
        KaalError::Auth(
            "this sign-in link expired or was already used. Start the connection again.".into(),
        )
    })?;
    if let Some(error) = provider_error {
        return Err(KaalError::Auth(format!(
            "the provider refused the sign-in: {error}"
        )));
    }
    let code = code
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| KaalError::Auth("the provider returned no authorization code".into()))?;
    let provider =
        provider(flow.kind).ok_or_else(|| KaalError::Config("unsupported provider".into()))?;

    let mut form = vec![
        ("grant_type".to_string(), "authorization_code".to_string()),
        ("code".to_string(), code.to_string()),
        ("client_id".to_string(), flow.client_id.clone()),
        ("client_secret".to_string(), flow.client_secret.clone()),
        ("redirect_uri".to_string(), flow.redirect_uri.clone()),
        ("code_verifier".to_string(), flow.verifier.clone()),
    ];
    for (key, value) in provider.extra_token {
        form.push((key.to_string(), value.to_string()));
    }
    let request = HttpRequest {
        method: "POST".into(),
        url: provider.token_url.to_string(),
        headers: [(
            "content-type".to_string(),
            "application/x-www-form-urlencoded".to_string(),
        )]
        .into_iter()
        .collect(),
        body: Some(Bytes::from(kaal_integrations::oauth::encode_form(&form))),
        timeout: Duration::from_secs(45),
    };
    let response = http.execute(request).await?;
    if !response.is_success() {
        let body = response.text();
        let message = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|value| {
                value
                    .get("error_description")
                    .or_else(|| value.get("error"))
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| body.chars().take(180).collect());
        return Err(KaalError::Auth(format!(
            "token exchange failed ({}): {message}",
            response.status
        )));
    }
    let value = response.json()?;
    let refresh_token = value
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            KaalError::Auth(
                "the provider returned no refresh token. Revoke KAAL's access in the provider \
                 console and connect again."
                    .into(),
            )
        })?
        .to_string();
    let credential = kaal_integrations::oauth::OAuthCredential {
        client_id: flow.client_id.clone(),
        client_secret: flow.client_secret,
        refresh_token,
        authorize_url: Some(provider.authorize_url.to_string()),
    };
    Ok(CompletedFlow {
        kind: flow.kind,
        display_name: flow.kind.display_name().to_string(),
        credential_json: serde_json::to_string(&credential)
            .map_err(|error| KaalError::Internal(format!("cannot encode credential: {error}")))?,
        client_id: flow.client_id,
        settings: flow.settings,
    })
}

/// Store a completed flow and verify it. Returns the persisted configuration.
pub async fn persist(
    state: &Arc<AppState>,
    completed: CompletedFlow,
) -> Result<kaal_core::IntegrationConfig> {
    let now = chrono::Utc::now();
    let existing = state
        .db
        .list_integrations()
        .await?
        .into_iter()
        .find(|config| config.kind == completed.kind);
    let id = existing
        .as_ref()
        .map(|config| config.id)
        .unwrap_or_else(kaal_core::IntegrationId::new);
    let key = existing
        .as_ref()
        .and_then(|config| config.credential_key.clone())
        .unwrap_or_else(|| format!("integration:{}", id.as_uuid()));
    state.vault.set(&key, &completed.credential_json)?;

    let mut merged = existing
        .as_ref()
        .map(|config| config.settings.clone())
        .unwrap_or_default();
    for (name, value) in completed.settings.clone() {
        if !value.trim().is_empty() {
            merged.insert(name, value);
        }
    }
    if !completed.client_id.is_empty() {
        merged.insert("client_id".into(), completed.client_id.clone());
    }

    let mut config = kaal_core::IntegrationConfig {
        id,
        kind: completed.kind,
        display_name: existing
            .as_ref()
            .map(|config| config.display_name.clone())
            .unwrap_or(completed.display_name),
        settings: merged,
        credential_key: Some(key),
        enabled: true,
        connected: false,
        last_checked_at: None,
        last_error: None,
        created_at: existing.as_ref().map(|c| c.created_at).unwrap_or(now),
        updated_at: now,
    };
    crate::routes::verify_and_record_state(state, &mut config).await;
    state.db.upsert_integration(&config).await?;
    Ok(config)
}

fn random_state() -> String {
    use rand::Rng;
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    hex_encode(&bytes)
}

fn random_verifier() -> String {
    use rand::Rng;
    let mut bytes = [0u8; 48];
    rand::rng().fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub fn code_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn encode(value: &str) -> String {
    kaal_integrations::oauth::urlencode(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_oauth_kinds_are_supported() {
        assert!(supports(IntegrationKind::OneDrive));
        assert!(supports(IntegrationKind::Dropbox));
        assert!(!supports(IntegrationKind::GitHub));
        assert!(!supports(IntegrationKind::PostgreSql));
    }

    #[test]
    fn google_is_never_served_by_the_embedded_window_flow() {
        for kind in [
            IntegrationKind::Gmail,
            IntegrationKind::GoogleDrive,
            IntegrationKind::GoogleCalendar,
            IntegrationKind::GoogleSheets,
        ] {
            assert!(!supports(kind), "{kind:?}");
        }
        let broker = OAuthBroker::new();
        let error = broker
            .start(
                IntegrationKind::Gmail,
                "id",
                "secret",
                "http://127.0.0.1:1/cb",
            )
            .unwrap_err();
        assert!(
            error.to_string().contains("native Google sign-in"),
            "{error}"
        );
    }

    #[test]
    fn authorization_url_carries_pkce_and_never_the_secret() {
        let broker = OAuthBroker::new();
        let flow = broker
            .start(
                IntegrationKind::OneDrive,
                "client-1",
                "secret-1",
                "http://127.0.0.1:41821/api/integrations/oauth/callback",
            )
            .unwrap();
        assert!(
            flow.url
                .starts_with("https://login.microsoftonline.com/common/oauth2/v2.0/authorize?")
        );
        assert!(flow.url.contains("code_challenge_method=S256"));
        assert!(flow.url.contains("offline_access"));
        assert!(flow.url.contains("state="));
        assert!(!flow.url.contains("secret-1"));
    }

    #[test]
    fn a_pending_flow_is_single_use() {
        let broker = OAuthBroker::new();
        let flow = broker
            .start(
                IntegrationKind::Dropbox,
                "id",
                "secret",
                "http://127.0.0.1:1/cb",
            )
            .unwrap();
        assert!(broker.take(&flow.state).is_some());
        assert!(broker.take(&flow.state).is_none());
    }

    #[test]
    fn a_remote_redirect_uri_is_rejected() {
        let broker = OAuthBroker::new();
        let error = broker
            .start(
                IntegrationKind::OneDrive,
                "id",
                "secret",
                "https://evil.example.com/cb",
            )
            .unwrap_err();
        assert!(error.to_string().contains("this machine"));
    }

    #[test]
    fn a_missing_secret_is_rejected() {
        let broker = OAuthBroker::new();
        assert!(
            broker
                .start(
                    IntegrationKind::Dropbox,
                    "id",
                    "  ",
                    "http://127.0.0.1:1/cb"
                )
                .is_err()
        );
    }

    #[test]
    fn code_challenge_matches_rfc_7636_example() {
        // verifier/challenge pair from RFC 7636 Appendix B
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            code_challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn state_values_are_unique_and_long() {
        let a = random_state();
        let b = random_state();
        assert_ne!(a, b);
        assert_eq!(a.len(), 64);
    }

    #[test]
    fn token_exchange_without_a_code_is_rejected() {
        let broker = OAuthBroker::new();
        let flow = broker
            .start(
                IntegrationKind::Dropbox,
                "id",
                "secret",
                "http://127.0.0.1:1/cb",
            )
            .unwrap();
        let http: Arc<dyn HttpTransport> = Arc::new(kaal_core::ReqwestTransport::new());
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let error = runtime
            .block_on(complete(&broker, http, &flow.state, None, None))
            .err()
            .expect("missing code must fail");
        assert!(error.to_string().contains("authorization code"));
    }

    #[test]
    fn provider_error_is_reported() {
        let broker = OAuthBroker::new();
        let flow = broker
            .start(
                IntegrationKind::Dropbox,
                "id",
                "secret",
                "http://127.0.0.1:1/cb",
            )
            .unwrap();
        let http: Arc<dyn HttpTransport> = Arc::new(kaal_core::ReqwestTransport::new());
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let error = runtime
            .block_on(complete(
                &broker,
                http,
                &flow.state,
                None,
                Some("access_denied"),
            ))
            .err()
            .expect("provider error must fail");
        assert!(error.to_string().contains("access_denied"));
    }
}
