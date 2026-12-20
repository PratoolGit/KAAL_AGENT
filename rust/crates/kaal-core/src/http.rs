use std::collections::BTreeMap;
use std::pin::Pin;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::Stream;

use crate::error::{KaalError, Result};

pub type ByteStream = Pin<Box<dyn Stream<Item = Result<Bytes>> + Send>>;

#[derive(Debug, Clone)]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body: Option<Bytes>,
    pub timeout: Duration,
}

impl HttpRequest {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            method: "GET".into(),
            url: url.into(),
            headers: BTreeMap::new(),
            body: None,
            timeout: Duration::from_secs(60),
        }
    }

    pub fn post_json(url: impl Into<String>, body: serde_json::Value) -> Self {
        let mut req = Self {
            method: "POST".into(),
            url: url.into(),
            headers: BTreeMap::new(),
            body: Some(Bytes::from(body.to_string())),
            timeout: Duration::from_secs(120),
        };
        req.headers
            .insert("content-type".into(), "application/json".into());
        req
    }

    pub fn header(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers
            .insert(key.into().to_ascii_lowercase(), value.into());
        self
    }

    pub fn bearer(self, token: &str) -> Self {
        self.header("authorization", format!("Bearer {token}"))
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn body_string(&self) -> Option<String> {
        self.body
            .as_ref()
            .map(|b| String::from_utf8_lossy(b).to_string())
    }
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Bytes,
}

impl HttpResponse {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).to_string()
    }

    pub fn json(&self) -> Result<serde_json::Value> {
        serde_json::from_slice(&self.body).map_err(|e| {
            KaalError::Provider(format!(
                "response was not valid JSON (status {}): {e}",
                self.status
            ))
        })
    }

    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// HTTP abstraction so providers, connectors and MCP transports can be tested
/// without network access. The production implementation is `ReqwestTransport`.
#[async_trait]
pub trait HttpTransport: Send + Sync {
    async fn execute(&self, request: HttpRequest) -> Result<HttpResponse>;

    /// Perform a request whose body is consumed incrementally (SSE).
    async fn execute_stream(&self, request: HttpRequest) -> Result<(u16, ByteStream)>;
}

#[derive(Debug, Clone, Default)]
pub struct ReqwestTransport {
    client: reqwest::Client,
}

impl ReqwestTransport {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::builder()
                .user_agent(concat!("KAAL/", env!("CARGO_PKG_VERSION")))
                .connect_timeout(Duration::from_secs(15))
                .build()
                .unwrap_or_default(),
        }
    }

    fn build(&self, request: &HttpRequest) -> Result<reqwest::RequestBuilder> {
        let method = reqwest::Method::from_bytes(request.method.as_bytes())
            .map_err(|e| KaalError::InvalidInput(format!("bad HTTP method: {e}")))?;
        let mut builder = self
            .client
            .request(method, &request.url)
            .timeout(request.timeout);
        for (key, value) in &request.headers {
            builder = builder.header(key, value);
        }
        if let Some(body) = &request.body {
            builder = builder.body(body.clone());
        }
        Ok(builder)
    }

    fn normalize_status_error(status: u16, body: &str) -> Option<KaalError> {
        let snippet = crate::text::truncate_chars(&crate::text::redact_secrets(body), 500);
        match status {
            401 | 403 => Some(KaalError::Auth(format!("HTTP {status}: {snippet}"))),
            404 => Some(KaalError::NotFound(format!("HTTP 404: {snippet}"))),
            408 => Some(KaalError::Timeout(0)),
            429 => Some(KaalError::RateLimited {
                retry_after_ms: 2_000,
                message: snippet,
            }),
            s if s >= 500 => Some(KaalError::Provider(format!("HTTP {status}: {snippet}"))),
            _ => None,
        }
    }
}

#[async_trait]
impl HttpTransport for ReqwestTransport {
    async fn execute(&self, request: HttpRequest) -> Result<HttpResponse> {
        let response = self.build(&request)?.send().await?;
        let status = response.status().as_u16();
        let headers = response
            .headers()
            .iter()
            .map(|(k, v)| {
                (
                    k.as_str().to_ascii_lowercase(),
                    v.to_str().unwrap_or_default().to_string(),
                )
            })
            .collect();
        let body = response.bytes().await?;
        let response = HttpResponse {
            status,
            headers,
            body,
        };
        if let Some(err) = Self::normalize_status_error(status, &response.text()) {
            return Err(err);
        }
        Ok(response)
    }

    async fn execute_stream(&self, request: HttpRequest) -> Result<(u16, ByteStream)> {
        let response = self.build(&request)?.send().await?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            let body = response.text().await.unwrap_or_default();
            return Err(
                Self::normalize_status_error(status, &body).unwrap_or_else(|| {
                    KaalError::Provider(format!(
                        "HTTP {status}: {}",
                        crate::text::truncate_chars(&body, 300)
                    ))
                }),
            );
        }
        let stream = response.bytes_stream();
        let mapped = futures_util::StreamExt::map(stream, |item| {
            item.map_err(|e| KaalError::Network(e.to_string()))
        });
        Ok((status, Box::pin(mapped)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_requests_with_headers_and_body() {
        let req = HttpRequest::post_json("https://example.test/v1", serde_json::json!({"a": 1}))
            .bearer("secret-token")
            .timeout(Duration::from_secs(5));
        assert_eq!(req.method, "POST");
        assert_eq!(
            req.headers.get("authorization").unwrap(),
            "Bearer secret-token"
        );
        assert!(req.body_string().unwrap().contains("\"a\":1"));
        assert_eq!(req.timeout, Duration::from_secs(5));
    }

    #[test]
    fn normalizes_http_failures() {
        assert!(matches!(
            ReqwestTransport::normalize_status_error(401, "bad key"),
            Some(KaalError::Auth(_))
        ));
        assert!(matches!(
            ReqwestTransport::normalize_status_error(429, "slow"),
            Some(KaalError::RateLimited { .. })
        ));
        assert!(matches!(
            ReqwestTransport::normalize_status_error(503, "down"),
            Some(KaalError::Provider(_))
        ));
        assert!(ReqwestTransport::normalize_status_error(200, "ok").is_none());
    }
}
