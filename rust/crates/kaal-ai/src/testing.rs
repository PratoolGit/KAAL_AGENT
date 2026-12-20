//! Deterministic HTTP doubles used by provider, voice, integration and MCP tests.

use std::collections::VecDeque;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::stream;
use kaal_core::{ByteStream, HttpRequest, HttpResponse, HttpTransport, KaalError, Result};
use parking_lot::Mutex;
use serde_json::Value;

#[derive(Debug, Clone)]
pub enum MockResponse {
    Json {
        status: u16,
        body: Value,
    },
    Raw {
        status: u16,
        body: String,
    },
    Bytes {
        status: u16,
        body: Bytes,
    },
    Sse {
        chunks: Vec<String>,
    },
    /// Pre-formatted SSE blocks (for `event:` lines), joined by blank lines.
    SseRaw {
        blocks: Vec<String>,
    },
    Failure(KaalError),
}

impl MockResponse {
    pub fn json(body: Value) -> Self {
        Self::Json { status: 200, body }
    }

    pub fn status(status: u16, body: Value) -> Self {
        Self::Json { status, body }
    }

    /// Exact binary body (needed for signature and installer tests).
    pub fn bytes(status: u16, body: impl Into<Bytes>) -> Self {
        Self::Bytes {
            status,
            body: body.into(),
        }
    }

    pub fn raw(status: u16, body: impl Into<String>) -> Self {
        Self::Raw {
            status,
            body: body.into(),
        }
    }

    /// Build an SSE response from fully formatted blocks.
    pub fn sse_raw(blocks: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::SseRaw {
            blocks: blocks.into_iter().map(Into::into).collect(),
        }
    }

    /// Build an SSE response from data payloads (each becomes `data: ...\n\n`).
    pub fn sse(chunks: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::Sse {
            chunks: chunks.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Default)]
pub struct MockTransport {
    responses: Mutex<VecDeque<MockResponse>>,
    pub requests: Mutex<Vec<HttpRequest>>,
}

impl MockTransport {
    pub fn new(responses: Vec<MockResponse>) -> Arc<Self> {
        Arc::new(Self {
            responses: Mutex::new(responses.into()),
            requests: Mutex::new(Vec::new()),
        })
    }

    pub fn push(&self, response: MockResponse) {
        self.responses.lock().push_back(response);
    }

    pub fn requests(&self) -> Vec<HttpRequest> {
        self.requests.lock().clone()
    }

    pub fn last_request(&self) -> Option<HttpRequest> {
        self.requests.lock().last().cloned()
    }

    pub fn last_body(&self) -> Option<Value> {
        self.last_request()
            .and_then(|r| r.body_string())
            .and_then(|b| serde_json::from_str(&b).ok())
    }

    fn next(&self) -> Result<MockResponse> {
        self.responses
            .lock()
            .pop_front()
            .ok_or_else(|| KaalError::Internal("mock transport ran out of responses".into()))
    }
}

#[async_trait]
impl HttpTransport for MockTransport {
    async fn execute(&self, request: HttpRequest) -> Result<HttpResponse> {
        self.requests.lock().push(request);
        match self.next()? {
            MockResponse::Json { status, body } => Ok(HttpResponse {
                status,
                headers: Default::default(),
                body: Bytes::from(body.to_string()),
            }),
            MockResponse::Raw { status, body } => Ok(HttpResponse {
                status,
                headers: Default::default(),
                body: Bytes::from(body),
            }),
            MockResponse::Bytes { status, body } => Ok(HttpResponse {
                status,
                headers: Default::default(),
                body,
            }),
            MockResponse::Sse { chunks } => Ok(HttpResponse {
                status: 200,
                headers: Default::default(),
                body: Bytes::from(chunks.join("\n\n")),
            }),
            MockResponse::SseRaw { blocks } => Ok(HttpResponse {
                status: 200,
                headers: Default::default(),
                body: Bytes::from(blocks.join("\n\n")),
            }),
            MockResponse::Failure(error) => Err(error),
        }
    }

    async fn execute_stream(&self, request: HttpRequest) -> Result<(u16, ByteStream)> {
        self.requests.lock().push(request);
        match self.next()? {
            MockResponse::Sse { chunks } => {
                let payload = chunks
                    .into_iter()
                    .map(|chunk| Bytes::from(format!("data: {chunk}\n\n")))
                    .collect::<Vec<_>>();
                let items: Vec<Result<Bytes>> = payload.into_iter().map(Ok).collect();
                Ok((200, Box::pin(stream::iter(items))))
            }
            MockResponse::SseRaw { blocks } => {
                let items: Vec<Result<Bytes>> = blocks
                    .into_iter()
                    .map(|block| Ok(Bytes::from(format!("{block}\n\n"))))
                    .collect();
                Ok((200, Box::pin(stream::iter(items))))
            }
            MockResponse::Json { status, body } => {
                if (200..300).contains(&status) {
                    let bytes = Bytes::from(body.to_string());
                    Ok((
                        status,
                        Box::pin(stream::iter(vec![Ok::<Bytes, KaalError>(bytes)])),
                    ))
                } else {
                    Err(match status {
                        401 | 403 => KaalError::Auth(body.to_string()),
                        429 => KaalError::RateLimited {
                            retry_after_ms: 10,
                            message: body.to_string(),
                        },
                        _ => KaalError::Provider(format!("HTTP {status}: {body}")),
                    })
                }
            }
            MockResponse::Raw { status, body } => {
                if (200..300).contains(&status) {
                    let bytes = Bytes::from(body);
                    Ok((
                        status,
                        Box::pin(stream::iter(vec![Ok::<Bytes, KaalError>(bytes)])),
                    ))
                } else {
                    Err(KaalError::Provider(format!("HTTP {status}: {body}")))
                }
            }
            MockResponse::Bytes { status, body } => {
                if (200..300).contains(&status) {
                    Ok((
                        status,
                        Box::pin(stream::iter(vec![Ok::<Bytes, KaalError>(body)])),
                    ))
                } else {
                    Err(KaalError::Provider(format!("HTTP {status}")))
                }
            }
            MockResponse::Failure(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mock_records_requests_and_returns_responses() {
        let transport =
            MockTransport::new(vec![MockResponse::json(serde_json::json!({"ok": true}))]);
        let response = transport
            .execute(HttpRequest::get("https://example.test"))
            .await
            .unwrap();
        assert_eq!(response.json().unwrap()["ok"], true);
        assert_eq!(transport.requests().len(), 1);
    }
}
