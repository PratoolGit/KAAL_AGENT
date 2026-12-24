//! Google Workspace connectors (Gmail, Calendar, Drive, Sheets) using an OAuth2
//! refresh token. Access tokens are cached until shortly before expiry.

use std::sync::Arc;

use async_trait::async_trait;
use kaal_core::{HttpTransport, KaalError, Result};
use kaal_security::SecretString;
use serde_json::{Value, json};

use crate::oauth::TokenCache;
use crate::{ActionSpec, ApiClient, Connector, IntegrationConfig, IntegrationKind};

const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const API_BASE: &str = "https://www.googleapis.com";

/// The OAuth scope a connector of this kind cannot work without.
pub fn required_scope(kind: IntegrationKind) -> Option<&'static str> {
    Some(match kind {
        IntegrationKind::Gmail => "https://www.googleapis.com/auth/gmail.modify",
        IntegrationKind::GoogleDrive => "https://www.googleapis.com/auth/drive.readonly",
        IntegrationKind::GoogleCalendar => "https://www.googleapis.com/auth/calendar",
        IntegrationKind::GoogleSheets => "https://www.googleapis.com/auth/spreadsheets",
        _ => return None,
    })
}

/// True when the space-separated granted-scope list contains `scope`.
pub fn grants(granted_scopes: &str, scope: &str) -> bool {
    granted_scopes
        .split_whitespace()
        .any(|granted| granted == scope)
}

/// Refuse to build a connector whose consent does not include its scope, so an
/// agent tool can never call an API the account never authorized.
fn ensure_authorized(config: &IntegrationConfig, kind: IntegrationKind) -> Result<()> {
    let (Some(granted), Some(required)) = (config.setting("granted_scopes"), required_scope(kind))
    else {
        // Legacy connections created before scopes were recorded keep working;
        // the provider still refuses anything they were not granted.
        return Ok(());
    };
    if grants(granted, required) {
        return Ok(());
    }
    Err(KaalError::Auth(format!(
        "{} is not authorised yet: KAAL does not have the Google permission `{required}`.          Authorize it under Settings → Integrations → Google account, then try again.",
        config.name
    )))
}

pub struct GoogleConnector {
    api: ApiClient,
    name: String,
    kind: IntegrationKind,
    calendar_id: String,
    spreadsheet_id: Option<String>,
    tokens: TokenCache,
}

impl GoogleConnector {
    pub fn new(
        http: Arc<dyn HttpTransport>,
        config: &IntegrationConfig,
        credential: SecretString,
    ) -> Result<Self> {
        let parsed = crate::oauth::parse_credential(
            &credential,
            config.setting("client_id").unwrap_or_default(),
            config.setting("client_secret").unwrap_or_default(),
        );
        if parsed.client_id.trim().is_empty() {
            return Err(KaalError::Config(format!(
                "{} needs a Google OAuth client id. Connect it with the Google sign-in flow \
                 (Settings → Integrations → Google account), or add `client_id` to its settings.",
                config.name
            )));
        }
        // Desktop ("installed app") clients are public: PKCE, the single-use
        // state and the loopback redirect are the security boundary, and a
        // client secret is optional.
        ensure_authorized(config, config.kind)?;
        Ok(Self {
            api: ApiClient::new(http.clone(), API_BASE),
            name: config.name.clone(),
            kind: config.kind,
            calendar_id: config
                .setting("calendar_id")
                .unwrap_or("primary")
                .to_string(),
            spreadsheet_id: config.setting("spreadsheet_id").map(str::to_string),
            tokens: TokenCache::new(http, TOKEN_URL, parsed, Vec::new()),
        })
    }

    pub async fn access_token(&self) -> Result<String> {
        self.tokens.access_token().await
    }

    async fn auth_get(&self, path: &str) -> Result<Value> {
        let token = self.access_token().await?;
        self.api
            .get(path, &[("authorization".into(), format!("Bearer {token}"))])
            .await
    }

    async fn auth_post(&self, path: &str, body: Value) -> Result<Value> {
        let token = self.access_token().await?;
        self.api
            .send_json(
                "POST",
                path,
                body,
                &[("authorization".into(), format!("Bearer {token}"))],
            )
            .await
    }

    /// Verify with the endpoint this connector actually uses.
    async fn verify(&self) -> Result<String> {
        match self.kind {
            IntegrationKind::Gmail => {
                let profile = self.auth_get("/gmail/v1/users/me/profile").await?;
                Ok(format!(
                    "Gmail reachable{}",
                    profile
                        .get("emailAddress")
                        .and_then(|value| value.as_str())
                        .map(|email| format!(" as {email}"))
                        .unwrap_or_default()
                ))
            }
            IntegrationKind::GoogleCalendar => {
                let list = self
                    .auth_get("/calendar/v3/users/me/calendarList?maxResults=1")
                    .await?;
                let count = list
                    .get("items")
                    .and_then(|value| value.as_array())
                    .map(|items| items.len())
                    .unwrap_or(0);
                Ok(format!("Calendar reachable ({count} calendar(s) visible)"))
            }
            IntegrationKind::GoogleDrive => {
                let about = self
                    .auth_get(
                        "/drive/v3/about?fields=user(emailAddress,displayName),storageQuota(limit)",
                    )
                    .await?;
                Ok(format!(
                    "Drive reachable{}",
                    about
                        .get("user")
                        .and_then(|user| user.get("emailAddress"))
                        .and_then(|value| value.as_str())
                        .map(|email| format!(" as {email}"))
                        .unwrap_or_default()
                ))
            }
            IntegrationKind::GoogleSheets => {
                let id = self.spreadsheet_id.clone().ok_or_else(|| {
                    KaalError::Config(
                        "Add the spreadsheet id to this integration's settings, then test again."
                            .into(),
                    )
                })?;
                let spreadsheet = self
                    .auth_get(&format!(
                        "/sheets/v4/spreadsheets/{id}?fields=properties.title"
                    ))
                    .await?;
                Ok(format!(
                    "Spreadsheet reachable: {}",
                    spreadsheet
                        .get("properties")
                        .and_then(|props| props.get("title"))
                        .and_then(|value| value.as_str())
                        .unwrap_or("untitled")
                ))
            }
            _ => Err(KaalError::Config(format!(
                "{} is not a Google Workspace connector",
                self.name
            ))),
        }
    }
}

#[async_trait]
impl Connector for GoogleConnector {
    fn kind(&self) -> IntegrationKind {
        self.kind
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn actions(&self) -> Vec<ActionSpec> {
        match self.kind {
            IntegrationKind::Gmail => vec![
                ActionSpec {
                    name: "list_messages",
                    description: "Search Gmail messages.",
                    input_schema: json!({
                        "type": "object",
                        "properties": {
                            "query": {"type": "string"},
                            "max_results": {"type": "integer"}
                        }
                    }),
                    write: false,
                },
                ActionSpec {
                    name: "get_message",
                    description: "Read a Gmail message by id.",
                    input_schema: json!({
                        "type": "object",
                        "properties": {"id": {"type": "string"}},
                        "required": ["id"]
                    }),
                    write: false,
                },
                ActionSpec {
                    name: "send_message",
                    description: "Send an email.",
                    input_schema: json!({
                        "type": "object",
                        "properties": {
                            "to": {"type": "string"},
                            "subject": {"type": "string"},
                            "body": {"type": "string"}
                        },
                        "required": ["to", "subject", "body"]
                    }),
                    write: true,
                },
            ],
            IntegrationKind::GoogleCalendar => vec![
                ActionSpec {
                    name: "list_events",
                    description: "List upcoming calendar events.",
                    input_schema: json!({
                        "type": "object",
                        "properties": {
                            "time_min": {"type": "string"},
                            "max_results": {"type": "integer"}
                        }
                    }),
                    write: false,
                },
                ActionSpec {
                    name: "create_event",
                    description: "Create a calendar event (RFC3339 times).",
                    input_schema: json!({
                        "type": "object",
                        "properties": {
                            "summary": {"type": "string"},
                            "start": {"type": "string"},
                            "end": {"type": "string"}
                        },
                        "required": ["summary", "start", "end"]
                    }),
                    write: true,
                },
            ],
            IntegrationKind::GoogleDrive => vec![ActionSpec {
                name: "list_files",
                description: "List Drive files.",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "query": {"type": "string"},
                        "max_results": {"type": "integer"}
                    }
                }),
                write: false,
            }],
            IntegrationKind::GoogleSheets => vec![
                ActionSpec {
                    name: "get_values",
                    description: "Read a range from a spreadsheet.",
                    input_schema: json!({
                        "type": "object",
                        "properties": {
                            "spreadsheet_id": {"type": "string"},
                            "range": {"type": "string"}
                        },
                        "required": ["spreadsheet_id", "range"]
                    }),
                    write: false,
                },
                ActionSpec {
                    name: "append_values",
                    description: "Append rows to a spreadsheet.",
                    input_schema: json!({
                        "type": "object",
                        "properties": {
                            "spreadsheet_id": {"type": "string"},
                            "range": {"type": "string"},
                            "values": {"type": "array", "items": {"type": "array", "items": {"type": "string"}}}
                        },
                        "required": ["spreadsheet_id", "range", "values"]
                    }),
                    write: true,
                },
            ],
            _ => Vec::new(),
        }
    }

    async fn test(&self) -> Result<String> {
        self.verify().await
    }

    async fn execute(&self, action: &str, args: Value) -> Result<Value> {
        let max = args
            .get("max_results")
            .and_then(|v| v.as_u64())
            .unwrap_or(10)
            .clamp(1, 50);
        match action {
            "list_messages" => {
                let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
                let encoded: String = query
                    .bytes()
                    .map(|b| {
                        if b.is_ascii_alphanumeric() || b == b' ' {
                            (b as char).to_string()
                        } else {
                            format!("%{b:02X}")
                        }
                    })
                    .collect();
                self.auth_get(&format!(
                    "/gmail/v1/users/me/messages?maxResults={max}&q={encoded}"
                ))
                .await
            }
            "get_message" => {
                let id = args
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| KaalError::InvalidInput("id is required".into()))?;
                self.auth_get(&format!("/gmail/v1/users/me/messages/{id}?format=full"))
                    .await
            }
            "send_message" => {
                let to = args
                    .get("to")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| KaalError::InvalidInput("to is required".into()))?;
                let subject = args.get("subject").and_then(|v| v.as_str()).unwrap_or("");
                let body = args.get("body").and_then(|v| v.as_str()).unwrap_or("");
                let raw = format!(
                    "To: {to}\r\nSubject: {subject}\r\nContent-Type: text/plain; charset=UTF-8\r\n\r\n{body}"
                );
                let encoded = crate::base64url(raw.as_bytes());
                self.auth_post("/gmail/v1/users/me/messages/send", json!({"raw": encoded}))
                    .await
            }
            "list_events" => {
                let time_min = args
                    .get("time_min")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| chrono::Utc::now().to_rfc3339());
                let encoded: String = time_min
                    .bytes()
                    .map(|b| {
                        if b.is_ascii_alphanumeric() || b == b'-' || b == b':' || b == b'.' {
                            (b as char).to_string()
                        } else {
                            format!("%{b:02X}")
                        }
                    })
                    .collect();
                self.auth_get(&format!(
                    "/calendar/v3/calendars/{}/events?timeMin={encoded}&maxResults={max}&singleEvents=true&orderBy=startTime",
                    self.calendar_id
                ))
                .await
            }
            "create_event" => {
                let body = json!({
                    "summary": args.get("summary").and_then(|v| v.as_str()).unwrap_or("Event"),
                    "start": {"dateTime": args.get("start").and_then(|v| v.as_str()).unwrap_or("")},
                    "end": {"dateTime": args.get("end").and_then(|v| v.as_str()).unwrap_or("")}
                });
                self.auth_post(
                    &format!("/calendar/v3/calendars/{}/events", self.calendar_id),
                    body,
                )
                .await
            }
            "list_files" => {
                let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
                let encoded: String = query
                    .bytes()
                    .map(|b| {
                        if b.is_ascii_alphanumeric() || b == b' ' || b == b'=' || b == b'\'' {
                            (b as char).to_string()
                        } else {
                            format!("%{b:02X}")
                        }
                    })
                    .collect();
                self.auth_get(&format!(
                    "/drive/v3/files?pageSize={max}&fields=files(id,name,mimeType,modifiedTime,size)&q={encoded}"
                ))
                .await
            }
            "get_values" => {
                let id = args
                    .get("spreadsheet_id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| KaalError::InvalidInput("spreadsheet_id is required".into()))?;
                let range = args
                    .get("range")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| KaalError::InvalidInput("range is required".into()))?;
                self.auth_get(&format!("/sheets/v4/spreadsheets/{id}/values/{range}"))
                    .await
            }
            "append_values" => {
                let id = args
                    .get("spreadsheet_id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| KaalError::InvalidInput("spreadsheet_id is required".into()))?;
                let range = args
                    .get("range")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| KaalError::InvalidInput("range is required".into()))?;
                let values = args.get("values").cloned().unwrap_or_else(|| json!([]));
                self.auth_post(
                    &format!(
                        "/sheets/v4/spreadsheets/{id}/values/{range}:append?valueInputOption=RAW"
                    ),
                    json!({"values": values}),
                )
                .await
            }
            other => Err(KaalError::NotFound(format!(
                "Google action `{other}` is not implemented"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kaal_ai::testing::{MockResponse, MockTransport};

    fn config(kind: IntegrationKind) -> IntegrationConfig {
        let mut config = IntegrationConfig::new(kind, "Google");
        config.settings.insert("client_id".into(), "client".into());
        config
            .settings
            .insert("client_secret".into(), "secret".into());
        config
    }

    #[tokio::test]
    async fn refreshes_token_then_calls_gmail() {
        let transport = MockTransport::new(vec![
            MockResponse::json(json!({"access_token": "ya29.test", "expires_in": 3600})),
            MockResponse::json(json!({"messages": [{"id": "m1"}]})),
        ]);
        let connector = GoogleConnector::new(
            transport.clone(),
            &config(IntegrationKind::Gmail),
            SecretString::new("refresh"),
        )
        .unwrap();
        let messages = connector
            .execute(
                "list_messages",
                json!({"query": "from:me", "max_results": 5}),
            )
            .await
            .unwrap();
        assert_eq!(messages["messages"][0]["id"], "m1");
        let requests = transport.requests();
        assert_eq!(requests[0].url, TOKEN_URL);
        assert!(requests[1].url.contains("/gmail/v1/users/me/messages"));
        assert_eq!(
            requests[1].headers.get("authorization").unwrap(),
            "Bearer ya29.test"
        );
    }

    #[tokio::test]
    async fn access_token_is_cached() {
        let transport = MockTransport::new(vec![MockResponse::json(
            json!({"access_token": "ya29.cached", "expires_in": 3600}),
        )]);
        let connector = GoogleConnector::new(
            transport.clone(),
            &config(IntegrationKind::GoogleCalendar),
            SecretString::new("r"),
        )
        .unwrap();
        assert_eq!(connector.access_token().await.unwrap(), "ya29.cached");
        assert_eq!(connector.access_token().await.unwrap(), "ya29.cached");
        assert_eq!(transport.requests().len(), 1);
    }

    #[tokio::test]
    async fn token_failure_is_an_auth_error() {
        let transport = MockTransport::new(vec![MockResponse::raw(400, "invalid_grant")]);
        let connector = GoogleConnector::new(
            transport,
            &config(IntegrationKind::GoogleDrive),
            SecretString::new("bad"),
        )
        .unwrap();
        let error = connector.access_token().await.unwrap_err();
        assert!(matches!(error, KaalError::Auth(_)));
    }

    #[tokio::test]
    async fn send_message_encodes_raw_email() {
        let transport = MockTransport::new(vec![
            MockResponse::json(json!({"access_token": "t", "expires_in": 3600})),
            MockResponse::json(json!({"id": "sent1"})),
        ]);
        let connector = GoogleConnector::new(
            transport.clone(),
            &config(IntegrationKind::Gmail),
            SecretString::new("r"),
        )
        .unwrap();
        let result = connector
            .execute(
                "send_message",
                json!({"to": "a@b.c", "subject": "Hi", "body": "Hello"}),
            )
            .await
            .unwrap();
        assert_eq!(result["id"], "sent1");
        let body = transport.last_body().unwrap();
        assert!(body["raw"].as_str().unwrap().len() > 10);
    }

    #[tokio::test]
    async fn gmail_verification_uses_the_gmail_endpoint() {
        let transport = MockTransport::new(vec![
            MockResponse::json(json!({"access_token": "t", "expires_in": 3600})),
            MockResponse::json(json!({"emailAddress": "me@example.com"})),
        ]);
        let connector = GoogleConnector::new(
            transport.clone(),
            &config(IntegrationKind::Gmail),
            SecretString::new("refresh"),
        )
        .unwrap();
        let detail = connector.test().await.unwrap();
        assert!(detail.contains("me@example.com"));
        let requests = transport.requests();
        assert!(
            requests[1].url.contains("/gmail/v1/users/me/profile"),
            "{}",
            requests[1].url
        );
    }

    #[tokio::test]
    async fn drive_verification_uses_the_about_endpoint() {
        let transport = MockTransport::new(vec![
            MockResponse::json(json!({"access_token": "t", "expires_in": 3600})),
            MockResponse::json(json!({"user": {"emailAddress": "me@example.com"}})),
        ]);
        let connector = GoogleConnector::new(
            transport.clone(),
            &config(IntegrationKind::GoogleDrive),
            SecretString::new("refresh"),
        )
        .unwrap();
        connector.test().await.unwrap();
        assert!(
            transport.requests()[1].url.contains("/drive/v3/about"),
            "{}",
            transport.requests()[1].url
        );
    }

    #[tokio::test]
    async fn calendar_verification_lists_calendars() {
        let transport = MockTransport::new(vec![
            MockResponse::json(json!({"access_token": "t", "expires_in": 3600})),
            MockResponse::json(json!({"items": [{"id": "primary"}]})),
        ]);
        let connector = GoogleConnector::new(
            transport.clone(),
            &config(IntegrationKind::GoogleCalendar),
            SecretString::new("refresh"),
        )
        .unwrap();
        let detail = connector.test().await.unwrap();
        assert!(detail.contains("Calendar reachable"));
        assert!(transport.requests()[1].url.contains("/calendarList"));
    }

    #[tokio::test]
    async fn sheets_verification_explains_a_missing_spreadsheet_id() {
        let connector = GoogleConnector::new(
            MockTransport::new(vec![]),
            &config(IntegrationKind::GoogleSheets),
            SecretString::new("refresh"),
        )
        .unwrap();
        let error = connector.test().await.unwrap_err();
        assert!(error.to_string().contains("spreadsheet id"));
    }

    #[tokio::test]
    async fn a_connector_without_client_credentials_says_so() {
        let mut config = IntegrationConfig::new(IntegrationKind::Gmail, "Gmail");
        config.settings.clear();
        let error = GoogleConnector::new(
            MockTransport::new(vec![]),
            &config,
            SecretString::new("bare-refresh-token"),
        )
        .err()
        .expect("must fail without a client id");
        assert!(error.to_string().contains("client id"), "{error}");
    }

    #[tokio::test]
    async fn a_connector_without_its_scope_refuses_to_run() {
        let mut config = config(IntegrationKind::Gmail);
        config.settings.insert(
            "granted_scopes".into(),
            "openid email profile https://www.googleapis.com/auth/drive.readonly".into(),
        );
        let error = GoogleConnector::new(
            MockTransport::new(vec![]),
            &config,
            SecretString::new("refresh"),
        )
        .err()
        .expect("gmail without its scope must not build");
        assert!(matches!(error, KaalError::Auth(_)), "{error}");
        assert!(error.to_string().contains("gmail.modify"), "{error}");
        assert!(error.to_string().contains("Google account"), "{error}");
    }

    #[tokio::test]
    async fn a_connector_with_its_scope_is_authorized() {
        let mut config = config(IntegrationKind::GoogleCalendar);
        config.settings.insert(
            "granted_scopes".into(),
            "openid email profile https://www.googleapis.com/auth/calendar".into(),
        );
        let connector = GoogleConnector::new(
            MockTransport::new(vec![]),
            &config,
            SecretString::new("refresh"),
        )
        .expect("calendar scope is granted");
        assert_eq!(connector.kind(), IntegrationKind::GoogleCalendar);
    }

    #[test]
    fn scope_matching_is_exact() {
        assert!(grants(
            "openid https://www.googleapis.com/auth/calendar",
            "https://www.googleapis.com/auth/calendar"
        ));
        assert!(!grants(
            "openid https://www.googleapis.com/auth/calendars",
            "https://www.googleapis.com/auth/calendar"
        ));
        assert!(!grants("", "https://www.googleapis.com/auth/calendar"));
        assert_eq!(
            required_scope(IntegrationKind::GoogleDrive),
            Some("https://www.googleapis.com/auth/drive.readonly")
        );
        assert_eq!(required_scope(IntegrationKind::GitHub), None);
    }

    #[tokio::test]
    async fn a_public_client_without_a_secret_can_refresh() {
        let transport = MockTransport::new(vec![MockResponse::json(
            json!({"access_token": "at", "expires_in": 3600}),
        )]);
        let mut config = IntegrationConfig::new(IntegrationKind::Gmail, "Gmail");
        config
            .settings
            .insert("client_id".into(), "desktop-client".into());
        config.settings.insert(
            "granted_scopes".into(),
            "https://www.googleapis.com/auth/gmail.modify".into(),
        );
        let connector = GoogleConnector::new(
            transport.clone(),
            &config,
            SecretString::new("refresh-token"),
        )
        .expect("a desktop client needs no secret");
        connector.access_token().await.unwrap();
        let body = transport
            .last_request()
            .and_then(|request| request.body_string())
            .unwrap();
        assert!(body.contains("client_id=desktop-client"));
        assert!(!body.contains("client_secret"), "{body}");
    }

    #[tokio::test]
    async fn a_json_credential_carries_its_own_client_registration() {
        let transport = MockTransport::new(vec![MockResponse::json(
            json!({"access_token": "t", "expires_in": 3600}),
        )]);
        let credential = json!({
            "client_id": "vault-id",
            "client_secret": "vault-secret",
            "refresh_token": "vault-rt"
        })
        .to_string();
        let connector = GoogleConnector::new(
            transport.clone(),
            &config(IntegrationKind::Gmail),
            SecretString::new(credential),
        )
        .unwrap();
        connector.access_token().await.unwrap();
        let body = transport
            .last_request()
            .and_then(|request| request.body_string())
            .unwrap();
        assert!(body.contains("client_id=vault-id"));
        assert!(body.contains("client_secret=vault-secret"));
    }
}
