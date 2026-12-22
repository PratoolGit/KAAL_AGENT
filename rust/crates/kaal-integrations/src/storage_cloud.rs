//! OneDrive (Microsoft Graph) and Dropbox file connectors.

use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use kaal_core::{HttpRequest, HttpTransport, KaalError, Result};
use kaal_security::SecretString;
use serde_json::{Value, json};

use crate::oauth::{OAuthCredential, TokenCache};
use crate::{ActionSpec, ApiClient, Connector, IntegrationKind};

const MICROSOFT_TOKEN_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const DROPBOX_TOKEN_URL: &str = "https://api.dropboxapi.com/oauth2/token";

/// A credential that may be a long-lived access token (manually pasted) or an
/// OAuth refresh token bundle written by the sign-in flow.
enum TokenSource {
    Static(SecretString),
    Refresh(TokenCache),
}

impl TokenSource {
    async fn access_token(&self) -> Result<String> {
        match self {
            TokenSource::Static(token) => Ok(token.expose().to_string()),
            TokenSource::Refresh(cache) => cache.access_token().await,
        }
    }
}

fn is_oauth_bundle(raw: &str) -> bool {
    serde_json::from_str::<OAuthCredential>(raw)
        .map(|credential| !credential.refresh_token.trim().is_empty())
        .unwrap_or(false)
}

async fn auth_headers(tokens: &TokenSource) -> Result<Vec<(String, String)>> {
    Ok(vec![(
        "authorization".into(),
        format!("Bearer {}", tokens.access_token().await?),
    )])
}

pub struct OneDriveConnector {
    api: ApiClient,
    name: String,
    tokens: TokenSource,
}

impl OneDriveConnector {
    pub fn new(http: Arc<dyn HttpTransport>, name: String, token: SecretString) -> Self {
        let tokens = if is_oauth_bundle(token.expose()) {
            let credential = crate::oauth::parse_credential(&token, "", "");
            TokenSource::Refresh(TokenCache::new(
                http.clone(),
                MICROSOFT_TOKEN_URL,
                credential,
                vec![(
                    "scope".into(),
                    "https://graph.microsoft.com/.default offline_access".into(),
                )],
            ))
        } else {
            TokenSource::Static(token)
        };
        Self {
            api: ApiClient::new(http, "https://graph.microsoft.com/v1.0"),
            name,
            tokens,
        }
    }

    async fn headers(&self) -> Result<Vec<(String, String)>> {
        auth_headers(&self.tokens).await
    }
}

#[async_trait]
impl Connector for OneDriveConnector {
    fn kind(&self) -> IntegrationKind {
        IntegrationKind::OneDrive
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn actions(&self) -> Vec<ActionSpec> {
        vec![
            ActionSpec {
                name: "list_files",
                description: "List files in the drive root or a folder.",
                input_schema: json!({
                    "type": "object",
                    "properties": {"path": {"type": "string", "description": "e.g. Documents/Notes"}}
                }),
                write: false,
            },
            ActionSpec {
                name: "upload_text",
                description: "Upload a small text file.",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "path": {"type": "string"},
                        "text": {"type": "string"}
                    },
                    "required": ["path", "text"]
                }),
                write: true,
            },
            ActionSpec {
                name: "download_text",
                description: "Download a text file.",
                input_schema: json!({
                    "type": "object",
                    "properties": {"path": {"type": "string"}},
                    "required": ["path"]
                }),
                write: false,
            },
        ]
    }

    async fn test(&self) -> Result<String> {
        let value = self
            .api
            .get(
                "/me/drive?$select=id,driveType,owner",
                &self.headers().await?,
            )
            .await?;
        Ok(format!(
            "connected to {} drive",
            value
                .get("driveType")
                .and_then(|v| v.as_str())
                .unwrap_or("OneDrive")
        ))
    }

    async fn execute(&self, action: &str, args: Value) -> Result<Value> {
        let path = args
            .get("path")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .trim_matches('/')
            .to_string();
        match action {
            "list_files" => {
                let endpoint = if path.is_empty() {
                    "/me/drive/root/children?$select=id,name,size,lastModifiedDateTime".to_string()
                } else {
                    format!(
                        "/me/drive/root:/{path}:/children?$select=id,name,size,lastModifiedDateTime"
                    )
                };
                self.api.get(&endpoint, &self.headers().await?).await
            }
            "upload_text" => {
                let text = args
                    .get("text")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| KaalError::InvalidInput("text is required".into()))?;
                if path.is_empty() {
                    return Err(KaalError::InvalidInput("path is required".into()));
                }
                let mut request = HttpRequest::post_json(
                    format!("https://graph.microsoft.com/v1.0/me/drive/root:/{path}:/content"),
                    Value::Null,
                );
                request.method = "PUT".into();
                request.body = Some(Bytes::from(text.to_string()));
                for (name, value) in self.headers().await? {
                    request = request.header(name, value);
                }
                self.api.send(request).await
            }
            "download_text" => {
                if path.is_empty() {
                    return Err(KaalError::InvalidInput("path is required".into()));
                }
                let response = self
                    .api
                    .send(
                        HttpRequest::get(format!(
                            "https://graph.microsoft.com/v1.0/me/drive/root:/{path}:/content"
                        ))
                        .header(
                            "authorization",
                            format!("Bearer {}", self.tokens.access_token().await?),
                        ),
                    )
                    .await;
                match response {
                    Ok(value) => Ok(value),
                    Err(_) => Ok(json!({"path": path, "note": "file is not JSON text"})),
                }
            }
            other => Err(KaalError::NotFound(format!(
                "OneDrive action `{other}` is not implemented"
            ))),
        }
    }
}

pub struct DropboxConnector {
    api: ApiClient,
    content: ApiClient,
    name: String,
    tokens: TokenSource,
}

impl DropboxConnector {
    pub fn new(http: Arc<dyn HttpTransport>, name: String, token: SecretString) -> Self {
        let tokens = if is_oauth_bundle(token.expose()) {
            let credential = crate::oauth::parse_credential(&token, "", "");
            TokenSource::Refresh(TokenCache::new(
                http.clone(),
                DROPBOX_TOKEN_URL,
                credential,
                Vec::new(),
            ))
        } else {
            TokenSource::Static(token)
        };
        Self {
            api: ApiClient::new(http.clone(), "https://api.dropboxapi.com/2"),
            content: ApiClient::new(http, "https://content.dropboxapi.com/2"),
            name,
            tokens,
        }
    }

    async fn headers(&self) -> Result<Vec<(String, String)>> {
        let mut headers = auth_headers(&self.tokens).await?;
        headers.push(("content-type".into(), "application/json".into()));
        Ok(headers)
    }
}

#[async_trait]
impl Connector for DropboxConnector {
    fn kind(&self) -> IntegrationKind {
        IntegrationKind::Dropbox
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn actions(&self) -> Vec<ActionSpec> {
        vec![
            ActionSpec {
                name: "list_folder",
                description: "List a Dropbox folder.",
                input_schema: json!({
                    "type": "object",
                    "properties": {"path": {"type": "string", "description": "empty for root"}}
                }),
                write: false,
            },
            ActionSpec {
                name: "upload_text",
                description: "Upload a text file.",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "path": {"type": "string"},
                        "text": {"type": "string"}
                    },
                    "required": ["path", "text"]
                }),
                write: true,
            },
        ]
    }

    async fn test(&self) -> Result<String> {
        let value = self
            .api
            .send_json(
                "POST",
                "/users/get_current_account",
                Value::Null,
                &self.headers().await?,
            )
            .await?;
        Ok(format!(
            "connected as {}",
            value
                .pointer("/name/display_name")
                .and_then(|v| v.as_str())
                .unwrap_or("Dropbox user")
        ))
    }

    async fn execute(&self, action: &str, args: Value) -> Result<Value> {
        match action {
            "list_folder" => {
                let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                self.api
                    .send_json(
                        "POST",
                        "/files/list_folder",
                        json!({"path": path, "limit": 100}),
                        &self.headers().await?,
                    )
                    .await
            }
            "upload_text" => {
                let path = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| KaalError::InvalidInput("path is required".into()))?;
                let text = args
                    .get("text")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| KaalError::InvalidInput("text is required".into()))?;
                let argument = json!({"path": path, "mode": "overwrite", "autorename": false});
                let mut request = HttpRequest::post_json(
                    "https://content.dropboxapi.com/2/files/upload".to_string(),
                    Value::Null,
                );
                request.body = Some(Bytes::from(text.to_string()));
                request = request
                    .header(
                        "authorization",
                        format!("Bearer {}", self.tokens.access_token().await?),
                    )
                    .header("content-type", "application/octet-stream")
                    .header("dropbox-api-arg", argument.to_string());
                self.content.send(request).await
            }
            other => Err(KaalError::NotFound(format!(
                "Dropbox action `{other}` is not implemented"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kaal_ai::testing::{MockResponse, MockTransport};

    #[tokio::test]
    async fn onedrive_lists_children() {
        let transport = MockTransport::new(vec![MockResponse::json(json!({
            "value": [{"id": "1", "name": "notes.txt"}]
        }))]);
        let connector =
            OneDriveConnector::new(transport.clone(), "OneDrive".into(), SecretString::new("t"));
        let files = connector.execute("list_files", json!({})).await.unwrap();
        assert_eq!(files["value"][0]["name"], "notes.txt");
        assert!(
            transport
                .last_request()
                .unwrap()
                .url
                .contains("/me/drive/root/children")
        );
    }

    #[tokio::test]
    async fn dropbox_lists_folder() {
        let transport = MockTransport::new(vec![MockResponse::json(json!({
            "entries": [{"name": "a.md", ".tag": "file"}]
        }))]);
        let connector =
            DropboxConnector::new(transport.clone(), "Dropbox".into(), SecretString::new("t"));
        let listing = connector
            .execute("list_folder", json!({"path": "/notes"}))
            .await
            .unwrap();
        assert_eq!(listing["entries"][0]["name"], "a.md");
        let body = transport.last_body().unwrap();
        assert_eq!(body["path"], "/notes");
    }

    fn oauth_bundle() -> SecretString {
        SecretString::new(
            json!({
                "client_id": "cid",
                "client_secret": "csecret",
                "refresh_token": "rt"
            })
            .to_string(),
        )
    }

    #[tokio::test]
    async fn onedrive_refreshes_an_oauth_bundle_first() {
        let transport = MockTransport::new(vec![
            MockResponse::json(json!({"access_token": "at", "expires_in": 3600})),
            MockResponse::json(json!({"driveType": "personal"})),
        ]);
        let connector =
            OneDriveConnector::new(transport.clone(), "OneDrive".into(), oauth_bundle());
        let detail = connector.test().await.unwrap();
        assert!(detail.contains("personal"));
        let requests = transport.requests();
        assert!(requests[0].url.contains("login.microsoftonline.com"));
        assert_eq!(
            requests[1].headers.get("authorization").unwrap(),
            "Bearer at"
        );
    }

    #[tokio::test]
    async fn dropbox_refreshes_an_oauth_bundle_first() {
        let transport = MockTransport::new(vec![
            MockResponse::json(json!({"access_token": "dbx", "expires_in": 14400})),
            MockResponse::json(json!({"name": {"display_name": "Pratool"}})),
        ]);
        let connector = DropboxConnector::new(transport.clone(), "Dropbox".into(), oauth_bundle());
        let detail = connector.test().await.unwrap();
        assert!(detail.contains("Pratool"));
        let requests = transport.requests();
        assert!(requests[0].url.contains("api.dropboxapi.com/oauth2/token"));
        assert_eq!(
            requests[1].headers.get("authorization").unwrap(),
            "Bearer dbx"
        );
    }

    #[tokio::test]
    async fn a_plain_access_token_is_used_directly() {
        let transport = MockTransport::new(vec![MockResponse::json(json!({"value": []}))]);
        let connector = OneDriveConnector::new(
            transport.clone(),
            "OneDrive".into(),
            SecretString::new("plain"),
        );
        connector.execute("list_files", json!({})).await.unwrap();
        assert_eq!(transport.requests().len(), 1);
        assert_eq!(
            transport.requests()[0]
                .headers
                .get("authorization")
                .unwrap(),
            "Bearer plain"
        );
    }
}
