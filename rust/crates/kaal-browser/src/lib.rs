//! Chrome DevTools Protocol client. KAAL drives a separate, isolated Chrome
//! profile — never the user's saved passwords or private session data.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use futures_util::{SinkExt, StreamExt};
use kaal_core::{
    HttpRequest, HttpTransport, KaalError, Result, RiskLevel, ToolCall, ToolCategory, ToolSource,
    ToolSpec,
};
use kaal_tools::{Tool, ToolContext, ToolOutcome, required_str};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::sync::Mutex as AsyncMutex;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageInfo {
    pub title: String,
    pub url: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetInfo {
    pub id: String,
    pub title: String,
    pub url: String,
    pub kind: String,
}

pub struct CdpConnection {
    socket: AsyncMutex<Socket>,
    next_id: AtomicU64,
    events: Mutex<Vec<(String, Value)>>,
}

impl CdpConnection {
    pub async fn connect(websocket_url: &str) -> Result<Arc<Self>> {
        let (socket, _) = connect_async(websocket_url)
            .await
            .map_err(|e| KaalError::Network(format!("cannot connect to Chrome: {e}")))?;
        Ok(Arc::new(Self {
            socket: AsyncMutex::new(socket),
            next_id: AtomicU64::new(1),
            events: Mutex::new(Vec::new()),
        }))
    }

    /// Send a CDP command and wait for the matching response id.
    pub async fn call(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let payload = json!({"id": id, "method": method, "params": params}).to_string();
        let mut socket = self.socket.lock().await;
        socket
            .send(Message::Text(payload.into()))
            .await
            .map_err(|e| KaalError::Network(format!("CDP send failed: {e}")))?;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        loop {
            let next = tokio::time::timeout_at(deadline, socket.next())
                .await
                .map_err(|_| KaalError::Timeout(30_000))?;
            let Some(message) = next else {
                return Err(KaalError::Network(
                    "Chrome closed the debugging socket".into(),
                ));
            };
            let message =
                message.map_err(|e| KaalError::Network(format!("CDP read failed: {e}")))?;
            let text = match message {
                Message::Text(text) => text.to_string(),
                Message::Binary(bytes) => String::from_utf8_lossy(&bytes).to_string(),
                Message::Close(_) => {
                    return Err(KaalError::Network("Chrome closed the connection".into()));
                }
                _ => continue,
            };
            let Ok(value) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if value.get("id").and_then(|v| v.as_u64()) == Some(id) {
                if let Some(error) = value.get("error") {
                    let message = error
                        .get("message")
                        .and_then(|v| v.as_str())
                        .unwrap_or("CDP error");
                    return Err(KaalError::Tool(format!("{method}: {message}")));
                }
                return Ok(value.get("result").cloned().unwrap_or(Value::Null));
            }
            if let Some(method) = value.get("method").and_then(|v| v.as_str()) {
                let mut events = self.events.lock();
                events.push((
                    method.to_string(),
                    value.get("params").cloned().unwrap_or(Value::Null),
                ));
                if events.len() > 200 {
                    events.remove(0);
                }
            }
        }
    }

    pub async fn evaluate(&self, expression: &str) -> Result<Value> {
        let result = self
            .call(
                "Runtime.evaluate",
                json!({
                    "expression": expression,
                    "returnByValue": true,
                    "awaitPromise": true
                }),
            )
            .await?;
        if let Some(exception) = result.get("exceptionDetails") {
            let message = exception
                .get("exception")
                .and_then(|e| e.get("description"))
                .and_then(|v| v.as_str())
                .or_else(|| exception.get("text").and_then(|v| v.as_str()))
                .unwrap_or("page script error");
            return Err(KaalError::Tool(message.to_string()));
        }
        Ok(result
            .pointer("/result/value")
            .cloned()
            .unwrap_or(Value::Null))
    }

    pub fn recent_events(&self) -> Vec<(String, Value)> {
        self.events.lock().clone()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserConfig {
    pub chrome_path: Option<PathBuf>,
    pub debug_port: u16,
    pub profile_dir: PathBuf,
    pub headless: bool,
}

impl BrowserConfig {
    pub fn new(profile_dir: PathBuf) -> Self {
        Self {
            chrome_path: None,
            debug_port: 9222,
            profile_dir,
            headless: false,
        }
    }
}

pub struct BrowserSession {
    pub config: BrowserConfig,
    pub connection: Arc<CdpConnection>,
    child: Mutex<Option<std::process::Child>>,
}

impl BrowserSession {
    /// Launch Chrome with a dedicated profile and connect to its debug socket.
    pub async fn launch(config: BrowserConfig, http: Arc<dyn HttpTransport>) -> Result<Arc<Self>> {
        let executable = config
            .chrome_path
            .clone()
            .or_else(find_chrome)
            .ok_or_else(|| {
                KaalError::Config(
                    "Chrome or Edge was not found. Install Chrome, or set the browser path in Settings → Browser."
                        .into(),
                )
            })?;
        tokio::fs::create_dir_all(&config.profile_dir).await?;
        let mut command = std::process::Command::new(&executable);
        command
            .arg(format!("--remote-debugging-port={}", config.debug_port))
            .arg(format!("--user-data-dir={}", config.profile_dir.display()))
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--disable-features=Translate")
            .arg("about:blank");
        if config.headless {
            command.arg("--headless=new");
        }
        let child = command
            .spawn()
            .map_err(|e| KaalError::Tool(format!("cannot start {}: {e}", executable.display())))?;

        let endpoint = format!("http://127.0.0.1:{}/json/version", config.debug_port);
        let mut websocket_url = None;
        for _ in 0..40 {
            if let Ok(response) = http.execute(HttpRequest::get(endpoint.clone())).await {
                if response.is_success() {
                    if let Ok(value) = response.json() {
                        if let Some(url) =
                            value.get("webSocketDebuggerUrl").and_then(|v| v.as_str())
                        {
                            websocket_url = Some(url.to_string());
                            break;
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        let websocket_url = websocket_url.ok_or_else(|| {
            KaalError::Network(format!(
                "Chrome started but its debugging endpoint on port {} never answered",
                config.debug_port
            ))
        })?;
        let connection = CdpConnection::connect(&websocket_url).await?;
        let _ = connection.call("Page.enable", json!({})).await;
        let _ = connection.call("Runtime.enable", json!({})).await;
        Ok(Arc::new(Self {
            config,
            connection,
            child: Mutex::new(Some(child)),
        }))
    }

    pub async fn navigate(&self, url: &str) -> Result<PageInfo> {
        if !(url.starts_with("http://") || url.starts_with("https://") || url.starts_with("about:"))
        {
            return Err(KaalError::InvalidInput(
                "only http(s) URLs can be opened in the controlled browser".into(),
            ));
        }
        self.connection
            .call("Page.navigate", json!({"url": url}))
            .await?;
        self.wait_for_load().await?;
        self.page_info().await
    }

    async fn wait_for_load(&self) -> Result<()> {
        for _ in 0..60 {
            let state = self
                .connection
                .evaluate("document.readyState")
                .await
                .unwrap_or(Value::Null);
            if state.as_str() == Some("complete") {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        Ok(())
    }

    pub async fn page_info(&self) -> Result<PageInfo> {
        let title = self
            .connection
            .evaluate("document.title")
            .await?
            .as_str()
            .unwrap_or_default()
            .to_string();
        let url = self
            .connection
            .evaluate("location.href")
            .await?
            .as_str()
            .unwrap_or_default()
            .to_string();
        let text = self
            .connection
            .evaluate("document.body ? document.body.innerText : ''")
            .await?
            .as_str()
            .unwrap_or_default()
            .to_string();
        Ok(PageInfo { title, url, text })
    }

    pub async fn click(&self, selector: &str) -> Result<()> {
        let script = format!(
            "(() => {{ const el = document.querySelector({sel}); if (!el) return 'missing'; el.click(); return 'clicked'; }})()",
            sel = serde_json::to_string(selector).unwrap_or_else(|_| "\"\"".into())
        );
        match self.connection.evaluate(&script).await?.as_str() {
            Some("clicked") => Ok(()),
            _ => Err(KaalError::NotFound(format!(
                "no element matches `{selector}`"
            ))),
        }
    }

    pub async fn type_text(&self, selector: &str, text: &str) -> Result<()> {
        let script = format!(
            "(() => {{ const el = document.querySelector({sel}); if (!el) return 'missing'; el.focus(); el.value = {text}; el.dispatchEvent(new Event('input', {{bubbles: true}})); el.dispatchEvent(new Event('change', {{bubbles: true}})); return 'typed'; }})()",
            sel = serde_json::to_string(selector).unwrap_or_else(|_| "\"\"".into()),
            text = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into())
        );
        match self.connection.evaluate(&script).await?.as_str() {
            Some("typed") => Ok(()),
            _ => Err(KaalError::NotFound(format!(
                "no element matches `{selector}`"
            ))),
        }
    }

    pub async fn screenshot(&self) -> Result<String> {
        let result = self
            .connection
            .call("Page.captureScreenshot", json!({"format": "png"}))
            .await?;
        result
            .get("data")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .ok_or_else(|| KaalError::Provider("Chrome returned no screenshot data".into()))
    }

    pub async fn list_targets(&self) -> Result<Vec<TargetInfo>> {
        let result = self.connection.call("Target.getTargets", json!({})).await?;
        Ok(result
            .get("targetInfos")
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        Some(TargetInfo {
                            id: item.get("targetId")?.as_str()?.to_string(),
                            title: item
                                .get("title")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                                .to_string(),
                            url: item
                                .get("url")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                                .to_string(),
                            kind: item
                                .get("type")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                                .to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    pub fn close(&self) {
        if let Some(mut child) = self.child.lock().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for BrowserSession {
    fn drop(&mut self) {
        self.close();
    }
}

/// Common Chrome/Edge install locations on Windows, plus PATH fallbacks.
pub fn find_chrome() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        for root in ["ProgramFiles", "ProgramFiles(x86)", "LocalAppData"] {
            if let Ok(base) = std::env::var(root) {
                candidates.push(PathBuf::from(&base).join(r"Google\Chrome\Application\chrome.exe"));
                candidates
                    .push(PathBuf::from(&base).join(r"Microsoft\Edge\Application\msedge.exe"));
            }
        }
    } else if cfg!(target_os = "macos") {
        candidates.push(PathBuf::from(
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        ));
        candidates.push(PathBuf::from(
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        ));
    } else {
        for name in [
            "google-chrome",
            "chromium",
            "chromium-browser",
            "microsoft-edge",
        ] {
            if let Some(found) = which(name) {
                candidates.push(found);
            }
        }
    }
    candidates.into_iter().find(|path| path.exists())
}

fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

// ---------------------------------------------------------------------------
// Tools
// ---------------------------------------------------------------------------

/// Lazily started, shared browser session used by the browser tools.
pub struct BrowserService {
    config: BrowserConfig,
    http: Arc<dyn HttpTransport>,
    session: AsyncMutex<Option<Arc<BrowserSession>>>,
}

impl BrowserService {
    pub fn new(config: BrowserConfig, http: Arc<dyn HttpTransport>) -> Arc<Self> {
        Arc::new(Self {
            config,
            http,
            session: AsyncMutex::new(None),
        })
    }

    pub async fn session(&self) -> Result<Arc<BrowserSession>> {
        let mut guard = self.session.lock().await;
        if let Some(existing) = guard.as_ref() {
            return Ok(existing.clone());
        }
        let started = BrowserSession::launch(self.config.clone(), self.http.clone()).await?;
        *guard = Some(started.clone());
        Ok(started)
    }

    pub async fn close(&self) {
        let mut guard = self.session.lock().await;
        if let Some(session) = guard.take() {
            session.close();
        }
    }
}

fn spec(name: &str, description: &str, schema: Value, risk: RiskLevel, approval: bool) -> ToolSpec {
    ToolSpec {
        name: name.into(),
        description: description.into(),
        input_schema: schema,
        category: ToolCategory::Browser,
        risk,
        requires_approval: approval,
        source: ToolSource::Builtin,
    }
}

pub struct NavigateTool {
    service: Arc<BrowserService>,
}

#[async_trait]
impl Tool for NavigateTool {
    fn spec(&self) -> ToolSpec {
        spec(
            "browser.navigate",
            "Open a URL in KAAL's isolated browser and return the page text.",
            json!({
                "type": "object",
                "properties": {
                    "url": {"type": "string"},
                    "max_chars": {"type": "integer", "description": "default 8000"}
                },
                "required": ["url"]
            }),
            RiskLevel::Medium,
            false,
        )
    }

    async fn invoke(&self, _ctx: &ToolContext, call: &ToolCall) -> Result<ToolOutcome> {
        let url = required_str(call, "url")?;
        let max = call
            .arguments
            .get("max_chars")
            .and_then(|v| v.as_u64())
            .unwrap_or(8_000)
            .min(60_000) as usize;
        let session = self.service.session().await?;
        let page = session.navigate(&url).await?;
        let text = kaal_core::text::truncate_chars(&page.text, max);
        Ok(ToolOutcome::text(kaal_core::text::fence_untrusted(
            &page.url,
            &format!("{}\n\n{text}", page.title),
        ))
        .with_detail(json!({"title": page.title, "url": page.url})))
    }
}

pub struct ReadPageTool {
    service: Arc<BrowserService>,
}

#[async_trait]
impl Tool for ReadPageTool {
    fn spec(&self) -> ToolSpec {
        spec(
            "browser.read",
            "Read the current page's title, URL and visible text.",
            json!({"type": "object", "properties": {}}),
            RiskLevel::Low,
            false,
        )
    }

    async fn invoke(&self, _ctx: &ToolContext, _call: &ToolCall) -> Result<ToolOutcome> {
        let session = self.service.session().await?;
        let page = session.page_info().await?;
        Ok(ToolOutcome::text(kaal_core::text::fence_untrusted(
            &page.url, &page.text,
        )))
    }
}

pub struct ClickTool {
    service: Arc<BrowserService>,
}

#[async_trait]
impl Tool for ClickTool {
    fn spec(&self) -> ToolSpec {
        spec(
            "browser.click",
            "Click the first element matching a CSS selector.",
            json!({
                "type": "object",
                "properties": {"selector": {"type": "string"}},
                "required": ["selector"]
            }),
            RiskLevel::Medium,
            true,
        )
    }

    async fn invoke(&self, _ctx: &ToolContext, call: &ToolCall) -> Result<ToolOutcome> {
        let selector = required_str(call, "selector")?;
        let session = self.service.session().await?;
        session.click(&selector).await?;
        Ok(ToolOutcome::text(format!("clicked `{selector}`")))
    }
}

pub struct TypeTool {
    service: Arc<BrowserService>,
}

#[async_trait]
impl Tool for TypeTool {
    fn spec(&self) -> ToolSpec {
        spec(
            "browser.type",
            "Fill an input matching a CSS selector.",
            json!({
                "type": "object",
                "properties": {
                    "selector": {"type": "string"},
                    "text": {"type": "string"}
                },
                "required": ["selector", "text"]
            }),
            RiskLevel::Medium,
            true,
        )
    }

    async fn invoke(&self, _ctx: &ToolContext, call: &ToolCall) -> Result<ToolOutcome> {
        let selector = required_str(call, "selector")?;
        let text = required_str(call, "text")?;
        let session = self.service.session().await?;
        session.type_text(&selector, &text).await?;
        Ok(ToolOutcome::text(format!("typed into `{selector}`")))
    }
}

pub struct ScreenshotTool {
    service: Arc<BrowserService>,
}

#[async_trait]
impl Tool for ScreenshotTool {
    fn spec(&self) -> ToolSpec {
        spec(
            "browser.screenshot",
            "Capture a screenshot of the current page.",
            json!({"type": "object", "properties": {}}),
            RiskLevel::Low,
            false,
        )
    }

    async fn invoke(&self, _ctx: &ToolContext, _call: &ToolCall) -> Result<ToolOutcome> {
        let session = self.service.session().await?;
        let data = session.screenshot().await?;
        Ok(ToolOutcome::text("page screenshot captured")
            .with_detail(json!({"image": format!("data:image/png;base64,{data}")})))
    }
}

pub fn browser_tools(service: Arc<BrowserService>) -> Vec<Arc<dyn Tool>> {
    vec![
        Arc::new(NavigateTool {
            service: service.clone(),
        }),
        Arc::new(ReadPageTool {
            service: service.clone(),
        }),
        Arc::new(ClickTool {
            service: service.clone(),
        }),
        Arc::new(TypeTool {
            service: service.clone(),
        }),
        Arc::new(ScreenshotTool { service }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;
    use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};

    async fn mock_cdp() -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut socket =
                tokio_tungstenite::accept_hdr_async(stream, |_: &Request, response: Response| {
                    Ok(response)
                })
                .await
                .unwrap();
            while let Some(Ok(message)) = socket.next().await {
                if let Message::Text(text) = message {
                    let value: Value = serde_json::from_str(&text).unwrap();
                    let id = value.get("id").cloned().unwrap_or(json!(0));
                    let method = value.get("method").and_then(|v| v.as_str()).unwrap_or("");
                    let result = match method {
                        "Runtime.evaluate" => {
                            let expression = value
                                .pointer("/params/expression")
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            let output = if expression.contains("document.title") {
                                json!("Mock page")
                            } else if expression.contains("location.href") {
                                json!("https://example.com/")
                            } else if expression.contains("innerText") {
                                json!("Hello from the mock page")
                            } else if expression.contains("document.readyState") {
                                json!("complete")
                            } else if expression.contains("click") {
                                json!("clicked")
                            } else if expression.contains("el.value") {
                                json!("typed")
                            } else {
                                json!("")
                            };
                            json!({"result": {"value": output}})
                        }
                        "Page.captureScreenshot" => json!({"data": "iVBORw0KGgo="}),
                        "Target.getTargets" => json!({"targetInfos": [
                            {"targetId": "t1", "title": "Mock page", "url": "https://example.com/", "type": "page"}
                        ]}),
                        _ => json!({}),
                    };
                    let response = json!({"id": id, "result": result}).to_string();
                    socket.send(Message::Text(response.into())).await.unwrap();
                }
            }
        });
        (format!("ws://127.0.0.1:{port}"), handle)
    }

    async fn session(url: &str) -> BrowserSession {
        let connection = CdpConnection::connect(url).await.unwrap();
        BrowserSession {
            config: BrowserConfig::new(PathBuf::from("test-profile")),
            connection,
            child: Mutex::new(None),
        }
    }

    #[tokio::test]
    async fn cdp_round_trip_and_page_helpers() {
        let (url, server) = mock_cdp().await;
        let session = session(&url).await;
        let info = session.page_info().await.unwrap();
        assert_eq!(info.title, "Mock page");
        assert!(info.text.contains("Hello"));
        session.click("#submit").await.unwrap();
        session.type_text("#email", "a@b.c").await.unwrap();
        assert_eq!(session.screenshot().await.unwrap(), "iVBORw0KGgo=");
        let targets = session.list_targets().await.unwrap();
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].kind, "page");
        server.abort();
    }

    #[tokio::test]
    async fn invalid_urls_are_rejected() {
        let (url, server) = mock_cdp().await;
        let session = session(&url).await;
        let error = session.navigate("file:///etc/passwd").await.unwrap_err();
        assert!(matches!(error, KaalError::InvalidInput(_)));
        server.abort();
    }
}
