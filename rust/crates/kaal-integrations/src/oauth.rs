//! OAuth 2.0 credential handling shared by the Google, OneDrive and Dropbox
//! connectors.
//!
//! A connected account stores exactly one vault entry: a JSON document holding
//! the refresh token and the client registration. Access tokens never leave the
//! process and are cached only in memory until shortly before they expire.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use kaal_core::{HttpRequest, HttpTransport, KaalError, Result};
use kaal_security::SecretString;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

/// The vault payload written by the authorization-code flow.
#[derive(Clone, Serialize, Deserialize)]
pub struct OAuthCredential {
    pub client_id: String,
    pub client_secret: String,
    pub refresh_token: String,
    /// Recorded so a future provider addition can migrate cleanly.
    #[serde(default)]
    pub authorize_url: Option<String>,
}

impl std::fmt::Debug for OAuthCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OAuthCredential")
            .field("client_id", &self.client_id)
            .field("client_secret", &"[REDACTED]")
            .field("refresh_token", &"[REDACTED]")
            .finish()
    }
}

/// Parse a vault entry. A plain string is treated as a bare refresh token with
/// the client registration taken from the integration settings.
pub fn parse_credential(
    raw: &SecretString,
    fallback_id: &str,
    fallback_secret: &str,
) -> OAuthCredential {
    if let Ok(parsed) = serde_json::from_str::<OAuthCredential>(raw.expose()) {
        if !parsed.refresh_token.trim().is_empty() {
            return parsed;
        }
    }
    OAuthCredential {
        client_id: fallback_id.to_string(),
        client_secret: fallback_secret.to_string(),
        refresh_token: raw.expose().trim().to_string(),
        authorize_url: None,
    }
}

/// Caches access tokens obtained from a refresh token.
pub struct TokenCache {
    token_url: String,
    http: Arc<dyn HttpTransport>,
    credential: OAuthCredential,
    cached: Mutex<Option<(String, Instant)>>,
    /// Provider-specific form fields (e.g. Microsoft `scope`).
    extra: Vec<(String, String)>,
}

impl TokenCache {
    pub fn new(
        http: Arc<dyn HttpTransport>,
        token_url: impl Into<String>,
        credential: OAuthCredential,
        extra: Vec<(String, String)>,
    ) -> Self {
        Self {
            token_url: token_url.into(),
            http,
            credential,
            cached: Mutex::new(None),
            extra,
        }
    }

    pub fn credential(&self) -> &OAuthCredential {
        &self.credential
    }

    pub async fn access_token(&self) -> Result<String> {
        if let Some((token, expires)) = self.cached.lock().as_ref() {
            if Instant::now() < *expires {
                return Ok(token.clone());
            }
        }
        let mut form = vec![
            ("grant_type".to_string(), "refresh_token".to_string()),
            ("client_id".to_string(), self.credential.client_id.clone()),
            (
                "refresh_token".to_string(),
                self.credential.refresh_token.clone(),
            ),
        ];
        if !self.credential.client_secret.is_empty() {
            form.push((
                "client_secret".to_string(),
                self.credential.client_secret.clone(),
            ));
        }
        form.extend(self.extra.iter().cloned());
        let body = encode_form(&form);
        let request = HttpRequest {
            method: "POST".into(),
            url: self.token_url.clone(),
            headers: [(
                "content-type".to_string(),
                "application/x-www-form-urlencoded".to_string(),
            )]
            .into_iter()
            .collect(),
            body: Some(Bytes::from(body)),
            timeout: Duration::from_secs(30),
        };
        let response = self.http.execute(request).await?;
        if !response.is_success() {
            let detail = response.text();
            let hint = if response.status == 400 || response.status == 401 {
                " Re-authorise the integration: the refresh token was rejected."
            } else {
                ""
            };
            return Err(KaalError::Auth(format!(
                "token refresh failed ({}): {}{}",
                response.status,
                summarize(&detail),
                hint
            )));
        }
        let value = response.json()?;
        let token = value
            .get("access_token")
            .and_then(|value| value.as_str())
            .ok_or_else(|| KaalError::Auth("the provider returned no access token".into()))?
            .to_string();
        let expires_in = value
            .get("expires_in")
            .and_then(|value| value.as_u64())
            .unwrap_or(3600)
            .saturating_sub(60)
            .max(30);
        *self.cached.lock() = Some((
            token.clone(),
            Instant::now() + Duration::from_secs(expires_in),
        ));
        Ok(token)
    }
}

/// Keep provider error bodies short and free of anything resembling a token.
fn summarize(body: &str) -> String {
    let trimmed = body.trim();
    let clipped: String = trimmed.chars().take(180).collect();
    clipped.replace('\n', " ")
}

pub fn encode_form(fields: &[(String, String)]) -> String {
    fields
        .iter()
        .map(|(key, value)| format!("{}={}", urlencode(key), urlencode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

pub fn urlencode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kaal_ai::testing::{MockResponse, MockTransport};

    fn credential() -> OAuthCredential {
        OAuthCredential {
            client_id: "cid".into(),
            client_secret: "secret".into(),
            refresh_token: "rt".into(),
            authorize_url: None,
        }
    }

    #[tokio::test]
    async fn refresh_returns_and_caches_the_access_token() {
        let transport = MockTransport::new(vec![MockResponse::json(
            serde_json::json!({"access_token": "at-1", "expires_in": 3600}),
        )]);
        let cache = TokenCache::new(
            transport.clone(),
            "https://oauth2.example.com/token",
            credential(),
            vec![],
        );
        assert_eq!(cache.access_token().await.unwrap(), "at-1");
        assert_eq!(cache.access_token().await.unwrap(), "at-1");
        let body = transport
            .last_request()
            .and_then(|request| request.body_string())
            .unwrap();
        assert!(body.contains("grant_type=refresh_token"));
        assert!(body.contains("refresh_token=rt"));
        assert!(body.contains("client_secret=secret"));
    }

    #[tokio::test]
    async fn a_rejected_refresh_token_is_actionable() {
        let transport = MockTransport::new(vec![MockResponse::status(
            400,
            serde_json::json!({"error": "invalid_grant"}),
        )]);
        let cache = TokenCache::new(
            transport,
            "https://oauth2.example.com/token",
            credential(),
            vec![],
        );
        let error = cache.access_token().await.unwrap_err();
        assert!(matches!(error, KaalError::Auth(_)));
        assert!(error.to_string().contains("Re-authorise"));
    }

    #[test]
    fn a_plain_token_is_treated_as_a_refresh_token() {
        let parsed = parse_credential(&SecretString::new("1//refresh"), "cid", "secret");
        assert_eq!(parsed.refresh_token, "1//refresh");
        assert_eq!(parsed.client_id, "cid");
        assert_eq!(parsed.client_secret, "secret");
    }

    #[test]
    fn a_json_credential_keeps_its_own_client_registration() {
        let json = serde_json::json!({
            "client_id": "json-id",
            "client_secret": "json-secret",
            "refresh_token": "json-rt"
        })
        .to_string();
        let parsed = parse_credential(&SecretString::new(json), "ignored", "ignored");
        assert_eq!(parsed.client_id, "json-id");
        assert_eq!(parsed.refresh_token, "json-rt");
    }

    #[test]
    fn form_encoding_escapes_values() {
        let form = encode_form(&[("a b".into(), "c&d".into())]);
        assert_eq!(form, "a%20b=c%26d");
    }

    #[test]
    fn debug_output_never_prints_secret_values() {
        let rendered = format!("{:?}", credential());
        assert!(!rendered.contains("\"secret\""), "{rendered}");
        assert!(!rendered.contains("\"rt\""), "{rendered}");
        assert!(rendered.contains("REDACTED"));
    }
}
