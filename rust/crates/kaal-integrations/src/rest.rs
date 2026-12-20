//! Generic REST connector for internal or third-party APIs.

use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use kaal_core::{HttpRequest, HttpTransport, KaalError, Result};
use kaal_security::SecretString;
use serde_json::{Value, json};

use crate::{ActionSpec, ApiClient, Connector, IntegrationConfig, IntegrationKind};

pub struct RestConnector {
    api: ApiClient,
    name: String,
    base_url: String,
    auth_header: String,
    token: Option<SecretString>,
}

impl RestConnector {
    pub fn new(
        http: Arc<dyn HttpTransport>,
        config: &IntegrationConfig,
        token: Option<SecretString>,
    ) -> Result<Self> {
        let base_url = config.require_setting("base_url")?;
        if !(base_url.starts_with("https://") || base_url.starts_with("http://127.0.0.1")) {
            return Err(KaalError::InvalidInput(
                "custom REST APIs must use https (or localhost)".into(),
            ));
        }
        Ok(Self {
            api: ApiClient::new(http, base_url.clone()),
            name: config.name.clone(),
            base_url,
            auth_header: config
                .setting("auth_header")
                .unwrap_or("authorization")
                .to_string(),
            token,
        })
    }

    fn headers(&self) -> Vec<(String, String)> {
        match &self.token {
            Some(token) => vec![(
                self.auth_header.clone(),
                format!("Bearer {}", token.expose()),
            )],
            None => Vec::new(),
        }
    }
}

#[async_trait]
impl Connector for RestConnector {
    fn kind(&self) -> IntegrationKind {
        IntegrationKind::RestApi
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn actions(&self) -> Vec<ActionSpec> {
        vec![
            ActionSpec {
                name: "get",
                description: "HTTP GET a path relative to the base URL.",
                input_schema: json!({
                    "type": "object",
                    "properties": {"path": {"type": "string"}},
                    "required": ["path"]
                }),
                write: false,
            },
            ActionSpec {
                name: "request",
                description: "Send an HTTP request (GET/POST/PUT/PATCH/DELETE).",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "method": {"type": "string", "enum": ["GET", "POST", "PUT", "PATCH", "DELETE"]},
                        "path": {"type": "string"},
                        "body": {"type": "object"}
                    },
                    "required": ["method", "path"]
                }),
                write: true,
            },
        ]
    }

    async fn test(&self) -> Result<String> {
        let mut request =
            HttpRequest::get(self.base_url.clone()).timeout(std::time::Duration::from_secs(20));
        for (name, value) in self.headers() {
            request = request.header(name, value);
        }
        let response = self.api.send(request).await;
        match response {
            Ok(_) => Ok(format!("{} answered", self.base_url)),
            Err(error) => Err(KaalError::Tool(format!(
                "{} did not answer successfully: {error}",
                self.base_url
            ))),
        }
    }

    async fn execute(&self, action: &str, args: Value) -> Result<Value> {
        let path = args
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| KaalError::InvalidInput("path is required".into()))?;
        if path.contains("..") {
            return Err(KaalError::InvalidInput(
                "path traversal is not allowed".into(),
            ));
        }
        match action {
            "get" => self.api.get(path, &self.headers()).await,
            "request" => {
                let method = args
                    .get("method")
                    .and_then(|v| v.as_str())
                    .unwrap_or("GET")
                    .to_uppercase();
                if !["GET", "POST", "PUT", "PATCH", "DELETE"].contains(&method.as_str()) {
                    return Err(KaalError::InvalidInput(format!(
                        "unsupported method `{method}`"
                    )));
                }
                let url = format!("{}{}", self.api.base_url, path);
                let body = args.get("body").cloned();
                let mut request = match &body {
                    Some(body) => HttpRequest::post_json(url, body.clone()),
                    None => HttpRequest::get(url),
                };
                request.method = method;
                if body.is_none() {
                    request.body = Some(Bytes::new());
                }
                for (name, value) in self.headers() {
                    request = request.header(name, value);
                }
                self.api.send(request).await
            }
            other => Err(KaalError::NotFound(format!(
                "REST action `{other}` is not implemented"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kaal_ai::testing::{MockResponse, MockTransport};

    fn config() -> IntegrationConfig {
        let mut config = IntegrationConfig::new(IntegrationKind::RestApi, "Internal");
        config
            .settings
            .insert("base_url".into(), "https://api.internal.test".into());
        config
    }

    #[tokio::test]
    async fn sends_requests_with_bearer_auth() {
        let transport = MockTransport::new(vec![MockResponse::json(json!({"ok": true}))]);
        let connector = RestConnector::new(
            transport.clone(),
            &config(),
            Some(SecretString::new("token123")),
        )
        .unwrap();
        let value = connector
            .execute(
                "request",
                json!({"method": "POST", "path": "/items", "body": {"a": 1}}),
            )
            .await
            .unwrap();
        assert_eq!(value["ok"], true);
        let request = transport.last_request().unwrap();
        assert_eq!(request.method, "POST");
        assert_eq!(request.url, "https://api.internal.test/items");
        assert_eq!(
            request.headers.get("authorization").unwrap(),
            "Bearer token123"
        );
    }

    #[tokio::test]
    async fn rejects_path_traversal_and_plain_http() {
        let connector = RestConnector::new(MockTransport::new(vec![]), &config(), None).unwrap();
        assert!(
            connector
                .execute("get", json!({"path": "/../../etc/passwd"}))
                .await
                .is_err()
        );
        let mut insecure = config();
        insecure
            .settings
            .insert("base_url".into(), "http://api.internal.test".into());
        assert!(RestConnector::new(MockTransport::new(vec![]), &insecure, None).is_err());
    }
}
