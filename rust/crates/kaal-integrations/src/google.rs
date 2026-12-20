//! Google Workspace connectors (Gmail, Calendar, Drive, Sheets) using an OAuth2
//! refresh token. Access tokens are cached until shortly before expiry.

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bytes::Bytes;
use kaal_core::{HttpRequest, HttpTransport, KaalError, Result};
use kaal_security::SecretString;
use parking_lot::Mutex;
use serde_json::{Value, json};

use crate::{ActionSpec, ApiClient, Connector, IntegrationConfig, IntegrationKind};

const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const API_BASE: &str = "https://www.googleapis.com";

pub struct GoogleConnector {
    http: Arc<dyn HttpTransport>,
    api: ApiClient,
    name: String,
    kind: IntegrationKind,
    client_id: String,
    client_secret: String,
    refresh_token: SecretString,
    calendar_id: String,
    cached: Mutex<Option<(String, Instant)>>,
}

impl GoogleConnector {
    pub fn new(
        http: Arc<dyn HttpTransport>,
        config: &IntegrationConfig,
        refresh_token: SecretString,
    ) -> Result<Self> {
        Ok(Self {
            api: ApiClient::new(http.clone(), API_BASE),
            http,
            name: config.name.clone(),
            kind: config.kind,
            client_id: config.require_setting("client_id")?,
            client_secret: config.require_setting("client_secret")?,
            refresh_token,
            calendar_id: config
                .setting("calendar_id")
                .unwrap_or("primary")
                .to_string(),
            cached: Mutex::new(None),
        })
    }

    pub async fn access_token(&self) -> Result<String> {
        if let Some((token, expires)) = self.cached.lock().as_ref() {
            if Instant::now() < *expires {
                return Ok(token.clone());
            }
        }
        let body = format!(
            "grant_type=refresh_token&client_id={}&client_secret={}&refresh_token={}",
            urlencode(&self.client_id),
            urlencode(&self.client_secret),
            urlencode(self.refresh_token.expose())
        );
        let request = HttpRequest {
            method: "POST".into(),
            url: TOKEN_URL.into(),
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
            return Err(KaalError::Auth(format!(
                "Google token refresh failed ({}). Re-authorise the integration.",
                response.status
            )));
        }
        let value = response.json()?;
        let token = value
            .get("access_token")
            .and_then(|v| v.as_str())
            .ok_or_else(|| KaalError::Auth("Google returned no access token".into()))?
            .to_string();
        let expires_in = value
            .get("expires_in")
            .and_then(|v| v.as_u64())
            .unwrap_or(3600);
        let expires = Instant::now() + Duration::from_secs(expires_in.saturating_sub(60));
        *self.cached.lock() = Some((token.clone(), expires));
        Ok(token)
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
}

fn urlencode(value: &str) -> String {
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
        let _ = self.access_token().await?;
        let user = self
            .auth_get("/oauth2/v3/userinfo")
            .await
            .unwrap_or_else(|_| json!({}));
        Ok(format!(
            "authorised{}",
            user.get("email")
                .and_then(|v| v.as_str())
                .map(|email| format!(" as {email}"))
                .unwrap_or_default()
        ))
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

    #[test]
    fn url_encoding_escapes_reserved_characters() {
        assert_eq!(urlencode("a b&c"), "a%20b%26c");
    }
}
