//! OneDrive (Microsoft Graph) and Dropbox file connectors.

use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use kaal_core::{HttpRequest, HttpTransport, KaalError, Result};
use kaal_security::SecretString;
use serde_json::{Value, json};

use crate::{ActionSpec, ApiClient, Connector, IntegrationKind};

pub struct OneDriveConnector {
    api: ApiClient,
    name: String,
    token: SecretString,
}

impl OneDriveConnector {
    pub fn new(http: Arc<dyn HttpTransport>, name: String, token: SecretString) -> Self {
        Self {
            api: ApiClient::new(http, "https://graph.microsoft.com/v1.0"),
            name,
            token,
        }
    }

    fn headers(&self) -> Vec<(String, String)> {
        vec![(
            "authorization".into(),
            format!("Bearer {}", self.token.expose()),
        )]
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
            .get("/me/drive?$select=id,driveType,owner", &self.headers())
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
                self.api.get(&endpoint, &self.headers()).await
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
                for (name, value) in self.headers() {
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
                        .header("authorization", format!("Bearer {}", self.token.expose())),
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
    token: SecretString,
}

impl DropboxConnector {
    pub fn new(http: Arc<dyn HttpTransport>, name: String, token: SecretString) -> Self {
        Self {
            api: ApiClient::new(http.clone(), "https://api.dropboxapi.com/2"),
            content: ApiClient::new(http, "https://content.dropboxapi.com/2"),
            name,
            token,
        }
    }

    fn headers(&self) -> Vec<(String, String)> {
        vec![
            (
                "authorization".into(),
                format!("Bearer {}", self.token.expose()),
            ),
            ("content-type".into(), "application/json".into()),
        ]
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
                &self.headers(),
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
                        &self.headers(),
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
                    .header("authorization", format!("Bearer {}", self.token.expose()))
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
}
