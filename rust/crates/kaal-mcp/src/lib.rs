//! Model Context Protocol client.
//!
//! Supports local stdio servers and remote streamable HTTP servers, with tool
//! and resource discovery, explicit trust, and permission-gated execution.

use std::collections::BTreeMap;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use kaal_core::{
    HttpRequest, HttpTransport, KaalError, Result, RiskLevel, ToolCall, ToolCategory, ToolSource,
    ToolSpec,
};
use kaal_tools::{Tool, ToolContext, ToolOutcome};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum McpTransportConfig {
    Stdio {
        command: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        env: BTreeMap<String, String>,
    },
    Http {
        url: String,
        #[serde(default)]
        headers: BTreeMap<String, String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerConfig {
    pub id: String,
    pub name: String,
    pub transport: McpTransportConfig,
    pub enabled: bool,
    /// Trusted servers may run tools without a per-call prompt at full autonomy.
    pub trusted: bool,
}

impl McpServerConfig {
    pub fn stdio(
        id: impl Into<String>,
        name: impl Into<String>,
        command: impl Into<String>,
        args: Vec<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            transport: McpTransportConfig::Stdio {
                command: command.into(),
                args,
                env: BTreeMap::new(),
            },
            enabled: true,
            trusted: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolInfo {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpResourceInfo {
    pub uri: String,
    pub name: String,
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerInfo {
    pub name: String,
    pub version: String,
    pub protocol_version: String,
}

struct StdioState {
    child: Child,
    stdin: tokio::process::ChildStdin,
    stdout: BufReader<tokio::process::ChildStdout>,
}

pub struct McpClient {
    pub config: McpServerConfig,
    http: Arc<dyn HttpTransport>,
    next_id: AtomicU64,
    stdio: Mutex<Option<StdioState>>,
    session_id: Mutex<Option<String>>,
    info: Mutex<Option<McpServerInfo>>,
}

impl McpClient {
    pub fn new(config: McpServerConfig, http: Arc<dyn HttpTransport>) -> Arc<Self> {
        Arc::new(Self {
            config,
            http,
            next_id: AtomicU64::new(1),
            stdio: Mutex::new(None),
            session_id: Mutex::new(None),
            info: Mutex::new(None),
        })
    }

    pub fn server_info(&self) -> Option<McpServerInfo> {
        self.info.try_lock().ok().and_then(|i| i.clone())
    }

    async fn ensure_stdio(&self) -> Result<()> {
        let mut guard = self.stdio.lock().await;
        if guard.is_some() {
            return Ok(());
        }
        let McpTransportConfig::Stdio { command, args, env } = &self.config.transport else {
            return Err(KaalError::Internal("not a stdio server".into()));
        };
        let mut process = Command::new(command);
        process
            .args(args)
            .envs(env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = process.spawn().map_err(|e| {
            KaalError::Tool(format!(
                "cannot start MCP server `{}` ({}): {e}",
                self.config.name, command
            ))
        })?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| KaalError::Tool("MCP server stdin unavailable".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| KaalError::Tool("MCP server stdout unavailable".into()))?;
        *guard = Some(StdioState {
            child,
            stdin,
            stdout: BufReader::new(stdout),
        });
        Ok(())
    }

    async fn send_stdio(&self, request: Value, id: u64) -> Result<Value> {
        self.ensure_stdio().await?;
        let mut guard = self.stdio.lock().await;
        let state = guard
            .as_mut()
            .ok_or_else(|| KaalError::Internal("MCP stdio state missing".into()))?;
        let mut line = serde_json::to_string(&request)?;
        line.push('\n');
        state
            .stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|e| KaalError::Tool(format!("MCP write failed: {e}")))?;
        state
            .stdin
            .flush()
            .await
            .map_err(|e| KaalError::Tool(format!("MCP flush failed: {e}")))?;
        let mut buffer = String::new();
        loop {
            buffer.clear();
            let read = tokio::time::timeout(
                std::time::Duration::from_secs(60),
                state.stdout.read_line(&mut buffer),
            )
            .await
            .map_err(|_| KaalError::Timeout(60_000))?
            .map_err(|e| KaalError::Tool(format!("MCP read failed: {e}")))?;
            if read == 0 {
                return Err(KaalError::Tool(format!(
                    "MCP server `{}` exited unexpectedly",
                    self.config.name
                )));
            }
            let trimmed = buffer.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            if value.get("id").and_then(|v| v.as_u64()) == Some(id) {
                return unwrap_rpc(value);
            }
        }
    }

    async fn send_http(&self, request: Value, id: u64) -> Result<Value> {
        let McpTransportConfig::Http { url, headers } = &self.config.transport else {
            return Err(KaalError::Internal("not an HTTP server".into()));
        };
        let mut http_request = HttpRequest::post_json(url.clone(), request)
            .header("accept", "application/json, text/event-stream")
            .timeout(std::time::Duration::from_secs(60));
        for (name, value) in headers {
            http_request = http_request.header(name.clone(), value.clone());
        }
        if let Some(session) = self.session_id.lock().await.clone() {
            http_request = http_request.header("mcp-session-id", session);
        }
        let response = self.http.execute(http_request).await?;
        if !response.is_success() {
            return Err(kaal_ai::errors::normalize_http_error(
                response.status,
                &response.text(),
            ));
        }
        if let Some(session) = response.headers.get("mcp-session-id") {
            *self.session_id.lock().await = Some(session.clone());
        }
        let content_type = response
            .headers
            .get("content-type")
            .cloned()
            .unwrap_or_default();
        if content_type.contains("text/event-stream") {
            let mut decoder = kaal_ai::sse::SseDecoder::new();
            for event in decoder.feed(&response.body) {
                let Ok(value) = serde_json::from_str::<Value>(&event.data) else {
                    continue;
                };
                if value.get("id").and_then(|v| v.as_u64()) == Some(id) {
                    return unwrap_rpc(value);
                }
            }
            return Err(KaalError::Tool(
                "MCP stream ended without a matching response".into(),
            ));
        }
        unwrap_rpc(response.json()?)
    }

    pub async fn request(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let request = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        match &self.config.transport {
            McpTransportConfig::Stdio { .. } => self.send_stdio(request, id).await,
            McpTransportConfig::Http { .. } => self.send_http(request, id).await,
        }
    }

    pub async fn initialize(&self) -> Result<McpServerInfo> {
        let result = self
            .request(
                "initialize",
                json!({
                    "protocolVersion": "2025-06-18",
                    "capabilities": {"roots": {"listChanged": false}, "sampling": {}},
                    "clientInfo": {"name": "KAAL", "version": env!("CARGO_PKG_VERSION")}
                }),
            )
            .await?;
        let info = McpServerInfo {
            name: result
                .pointer("/serverInfo/name")
                .and_then(|v| v.as_str())
                .unwrap_or(&self.config.name)
                .to_string(),
            version: result
                .pointer("/serverInfo/version")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string(),
            protocol_version: result
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string(),
        };
        *self.info.lock().await = Some(info.clone());
        // Notification; failures are not fatal.
        let _ = self.notify("notifications/initialized", json!({})).await;
        Ok(info)
    }

    pub async fn notify(&self, method: &str, params: Value) -> Result<()> {
        let notification = json!({"jsonrpc": "2.0", "method": method, "params": params});
        match &self.config.transport {
            McpTransportConfig::Stdio { .. } => {
                self.ensure_stdio().await?;
                let mut guard = self.stdio.lock().await;
                if let Some(state) = guard.as_mut() {
                    let mut line = serde_json::to_string(&notification)?;
                    line.push('\n');
                    state.stdin.write_all(line.as_bytes()).await?;
                    state.stdin.flush().await?;
                }
                Ok(())
            }
            McpTransportConfig::Http { url, .. } => {
                let mut request = HttpRequest::post_json(url.clone(), notification);
                if let Some(session) = self.session_id.lock().await.clone() {
                    request = request.header("mcp-session-id", session);
                }
                let _ = self.http.execute(request).await;
                Ok(())
            }
        }
    }

    pub async fn list_tools(&self) -> Result<Vec<McpToolInfo>> {
        let result = self.request("tools/list", json!({})).await?;
        Ok(result
            .get("tools")
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        Some(McpToolInfo {
                            name: item.get("name")?.as_str()?.to_string(),
                            description: item
                                .get("description")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                                .to_string(),
                            input_schema: item
                                .get("inputSchema")
                                .cloned()
                                .unwrap_or_else(|| json!({"type": "object"})),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    pub async fn call_tool(&self, name: &str, arguments: Value) -> Result<String> {
        let result = self
            .request("tools/call", json!({"name": name, "arguments": arguments}))
            .await?;
        if result.get("isError").and_then(|v| v.as_bool()) == Some(true) {
            return Err(KaalError::Tool(format!(
                "MCP tool `{name}` reported an error: {}",
                render_content(&result)
            )));
        }
        Ok(render_content(&result))
    }

    pub async fn list_resources(&self) -> Result<Vec<McpResourceInfo>> {
        let result = self.request("resources/list", json!({})).await?;
        Ok(result
            .get("resources")
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        Some(McpResourceInfo {
                            uri: item.get("uri")?.as_str()?.to_string(),
                            name: item
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                                .to_string(),
                            mime_type: item
                                .get("mimeType")
                                .and_then(|v| v.as_str())
                                .map(str::to_string),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    pub async fn read_resource(&self, uri: &str) -> Result<String> {
        let result = self.request("resources/read", json!({"uri": uri})).await?;
        let mut out = String::new();
        if let Some(contents) = result.get("contents").and_then(|v| v.as_array()) {
            for item in contents {
                if let Some(text) = item.get("text").and_then(|v| v.as_str()) {
                    out.push_str(text);
                    out.push('\n');
                }
            }
        }
        Ok(out.trim().to_string())
    }

    pub async fn ping(&self) -> Result<()> {
        self.request("ping", json!({})).await.map(|_| ())
    }

    pub async fn shutdown(&self) {
        let mut guard = self.stdio.lock().await;
        if let Some(mut state) = guard.take() {
            let _ = state.child.kill().await;
        }
    }
}

fn unwrap_rpc(value: Value) -> Result<Value> {
    if let Some(error) = value.get("error") {
        let message = error
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("MCP error");
        let code = error.get("code").and_then(|v| v.as_i64()).unwrap_or(0);
        return Err(KaalError::Tool(format!("MCP error {code}: {message}")));
    }
    Ok(value.get("result").cloned().unwrap_or(Value::Null))
}

fn render_content(result: &Value) -> String {
    let mut parts = Vec::new();
    if let Some(content) = result.get("content").and_then(|v| v.as_array()) {
        for item in content {
            match item.get("type").and_then(|v| v.as_str()) {
                Some("text") => {
                    if let Some(text) = item.get("text").and_then(|v| v.as_str()) {
                        parts.push(text.to_string());
                    }
                }
                Some(other) => parts.push(format!("[{other} content]")),
                None => {}
            }
        }
    }
    if parts.is_empty() {
        result.to_string()
    } else {
        parts.join("\n")
    }
}

/// Adapts an MCP tool to KAAL's tool registry.
pub struct McpTool {
    pub server_id: String,
    pub server_name: String,
    pub tool: McpToolInfo,
    pub client: Arc<McpClient>,
    pub trusted: bool,
}

/// Registry prefix shared by every tool of one server, e.g. `mcp.files.`.
pub fn tool_prefix(server_name: &str) -> String {
    format!("mcp.{}.", sanitize(server_name))
}

#[async_trait]
impl Tool for McpTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: format!(
                "{}{}",
                tool_prefix(&self.server_name),
                sanitize(&self.tool.name)
            ),
            description: format!("[MCP: {}] {}", self.server_name, self.tool.description),
            input_schema: self.tool.input_schema.clone(),
            category: ToolCategory::Mcp,
            risk: if self.trusted {
                RiskLevel::Medium
            } else {
                RiskLevel::High
            },
            requires_approval: !self.trusted,
            source: ToolSource::Mcp,
        }
    }

    async fn invoke(&self, _ctx: &ToolContext, call: &ToolCall) -> Result<ToolOutcome> {
        let text = self
            .client
            .call_tool(&self.tool.name, call.arguments.clone())
            .await?;
        Ok(ToolOutcome::text(kaal_core::text::fence_untrusted(
            &format!("mcp:{}", self.server_name),
            &text,
        )))
    }
}

fn sanitize(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect()
}

/// Owns running MCP clients and their discovered tools.
#[derive(Default)]
pub struct McpManager {
    clients: parking_lot::RwLock<BTreeMap<String, Arc<McpClient>>>,
}

impl McpManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn client(&self, id: &str) -> Option<Arc<McpClient>> {
        self.clients.read().get(id).cloned()
    }

    pub fn running(&self) -> Vec<String> {
        self.clients.read().keys().cloned().collect()
    }

    pub async fn start(
        &self,
        config: McpServerConfig,
        http: Arc<dyn HttpTransport>,
    ) -> Result<Arc<McpClient>> {
        if !config.enabled {
            return Err(KaalError::Config(format!(
                "MCP server `{}` is disabled",
                config.name
            )));
        }
        let client = McpClient::new(config.clone(), http);
        client.initialize().await?;
        self.clients
            .write()
            .insert(config.id.clone(), client.clone());
        Ok(client)
    }

    pub async fn stop(&self, id: &str) {
        let client = self.clients.write().remove(id);
        if let Some(client) = client {
            client.shutdown().await;
        }
    }

    /// Discover tools and register them into a registry.
    pub async fn register_tools(&self, registry: &kaal_tools::ToolRegistry) -> Result<usize> {
        let clients = self.clients.read().values().cloned().collect::<Vec<_>>();
        let mut count = 0;
        for client in clients {
            let tools = client.list_tools().await?;
            for tool in tools {
                registry.register(Arc::new(McpTool {
                    server_id: client.config.id.clone(),
                    server_name: client.config.name.clone(),
                    tool,
                    client: client.clone(),
                    trusted: client.config.trusted,
                }));
                count += 1;
            }
        }
        Ok(count)
    }

    pub async fn shutdown_all(&self) {
        let clients = self.clients.read().values().cloned().collect::<Vec<_>>();
        for client in clients {
            client.shutdown().await;
        }
        self.clients.write().clear();
    }
}

/// Remote MCP endpoints must be TLS, or loopback for a local sidecar. Checked
/// before a URL is saved so an invalid one never reaches the network.
pub fn check_remote_url(url: &str) -> Result<()> {
    if url.starts_with("https://")
        || url.starts_with("http://127.0.0.1")
        || url.starts_with("http://localhost")
    {
        Ok(())
    } else {
        Err(KaalError::InvalidInput(
            "remote MCP servers must use https (or http on localhost)".into(),
        ))
    }
}

/// Validate a server configuration before saving it.
pub fn validate_config(config: &McpServerConfig) -> Result<()> {
    if config.name.trim().is_empty() {
        return Err(KaalError::InvalidInput(
            "MCP server name is required".into(),
        ));
    }
    match &config.transport {
        McpTransportConfig::Stdio { command, .. } => {
            if command.trim().is_empty() {
                return Err(KaalError::InvalidInput(
                    "stdio MCP servers need a command".into(),
                ));
            }
        }
        McpTransportConfig::Http { url, .. } => check_remote_url(url)?,
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kaal_ai::testing::{MockResponse, MockTransport};

    fn fixture() -> String {
        format!(
            "{}/tests/fixtures/mock_server.py",
            env!("CARGO_MANIFEST_DIR")
        )
    }

    #[tokio::test]
    async fn stdio_server_end_to_end() {
        let config = McpServerConfig::stdio("mock", "mock", "python3", vec![fixture()]);
        let client = McpClient::new(config, MockTransport::new(vec![]));
        let info = client.initialize().await.unwrap();
        assert_eq!(info.protocol_version, "2025-06-18");
        let tools = client.list_tools().await.unwrap();
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].name, "echo");
        let echoed = client
            .call_tool("echo", json!({"text": "hello"}))
            .await
            .unwrap();
        assert_eq!(echoed, "hello");
        let sum = client
            .call_tool("add", json!({"a": 2, "b": 3}))
            .await
            .unwrap();
        assert_eq!(sum, "5.0");
        let resources = client.list_resources().await.unwrap();
        assert_eq!(resources[0].uri, "mock://greeting");
        let content = client.read_resource("mock://greeting").await.unwrap();
        assert!(content.contains("hello from mock resource"));
        client.ping().await.unwrap();
        client.shutdown().await;
    }

    #[tokio::test]
    async fn unknown_tool_returns_an_error() {
        let config = McpServerConfig::stdio("mock", "mock", "python3", vec![fixture()]);
        let client = McpClient::new(config, MockTransport::new(vec![]));
        client.initialize().await.unwrap();
        let error = client.call_tool("missing", json!({})).await.unwrap_err();
        assert!(error.to_string().contains("unknown tool"));
        client.shutdown().await;
    }

    #[tokio::test]
    async fn http_transport_handles_sse_responses() {
        let transport = MockTransport::new(vec![
            MockResponse::json(json!({
                "jsonrpc": "2.0", "id": 1,
                "result": {"protocolVersion": "2025-06-18", "serverInfo": {"name": "remote", "version": "2.0"}}
            })),
            MockResponse::json(json!({"jsonrpc": "2.0"})),
            MockResponse::sse([
                r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"search","description":"Search"}]}}"#,
            ]),
        ]);
        let config = McpServerConfig {
            id: "remote".into(),
            name: "remote".into(),
            transport: McpTransportConfig::Http {
                url: "https://mcp.example.com/mcp".into(),
                headers: BTreeMap::new(),
            },
            enabled: true,
            trusted: true,
        };
        let client = McpClient::new(config, transport.clone());
        client.initialize().await.unwrap();
        let tools = client.list_tools().await.unwrap();
        assert_eq!(tools[0].name, "search");
        let request = transport.last_request().unwrap();
        assert_eq!(request.url, "https://mcp.example.com/mcp");
        assert!(
            request
                .headers
                .get("accept")
                .unwrap()
                .contains("text/event-stream")
        );
    }

    #[tokio::test]
    async fn tools_are_registered_with_namespaced_names() {
        let manager = McpManager::new();
        let config = McpServerConfig::stdio("mock", "Mock Server", "python3", vec![fixture()]);
        manager
            .start(config, MockTransport::new(vec![]))
            .await
            .unwrap();
        let registry = kaal_tools::ToolRegistry::default();
        let count = manager.register_tools(&registry).await.unwrap();
        assert_eq!(count, 2);
        let specs = registry.specs();
        assert!(specs.iter().any(|s| s.name == "mcp.mock_server.echo"));
        assert!(specs.iter().all(|s| s.requires_approval));
        manager.shutdown_all().await;
    }

    #[test]
    fn config_validation_rejects_unsafe_urls() {
        let mut config = McpServerConfig {
            id: "x".into(),
            name: "x".into(),
            transport: McpTransportConfig::Http {
                url: "http://example.com/mcp".into(),
                headers: BTreeMap::new(),
            },
            enabled: true,
            trusted: false,
        };
        assert!(validate_config(&config).is_err());
        config.transport = McpTransportConfig::Http {
            url: "https://example.com/mcp".into(),
            headers: BTreeMap::new(),
        };
        assert!(validate_config(&config).is_ok());
        config.name = "  ".into();
        assert!(validate_config(&config).is_err());
    }
}
