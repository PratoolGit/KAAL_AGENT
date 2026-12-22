//! Tool abstraction and registry.
//!
//! Tools are the only way the agent can affect the world. Each declares a JSON
//! schema, a risk level and whether it needs approval; execution is wrapped
//! with timeouts, output truncation and secret redaction.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use kaal_core::{HttpTransport, KaalError, Result, RiskLevel, ToolCall, ToolResult, ToolSpec};
use kaal_memory::MemoryStore;
use parking_lot::RwLock;
use serde_json::Value;

pub mod builtin;

pub use builtin::{
    ClipboardBridge, FsListTool, FsReadTool, FsWriteTool, MemoryForgetTool, MemorySaveTool,
    MemorySearchTool, ShellExecTool, TimeNowTool, WebFetchTool, builtin_tools, test_context,
};

/// Everything a tool may touch. There is no global state and no ambient
/// authority: a tool can only use what the context exposes.
pub struct ToolContext {
    pub workspace: PathBuf,
    pub data_dir: PathBuf,
    pub http: Arc<dyn HttpTransport>,
    pub memory: Arc<MemoryStore>,
    pub clipboard: Arc<dyn ClipboardBridge>,
    pub max_output_chars: usize,
}

impl ToolContext {
    pub fn new(
        workspace: PathBuf,
        data_dir: PathBuf,
        http: Arc<dyn HttpTransport>,
        memory: Arc<MemoryStore>,
        clipboard: Arc<dyn ClipboardBridge>,
    ) -> Self {
        Self {
            workspace,
            data_dir,
            http,
            memory,
            clipboard,
            max_output_chars: 16_000,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ToolOutcome {
    pub content: String,
    pub detail: Option<Value>,
    pub truncated: bool,
}

impl ToolOutcome {
    pub fn text(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            detail: None,
            truncated: false,
        }
    }

    pub fn with_detail(mut self, detail: Value) -> Self {
        self.detail = Some(detail);
        self
    }
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn spec(&self) -> ToolSpec;
    async fn invoke(&self, ctx: &ToolContext, call: &ToolCall) -> Result<ToolOutcome>;
}

pub struct ToolRegistry {
    tools: RwLock<BTreeMap<String, Arc<dyn Tool>>>,
    disabled: RwLock<std::collections::BTreeSet<String>>,
    timeout: Duration,
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new(Duration::from_secs(120))
    }
}

impl ToolRegistry {
    pub fn new(timeout: Duration) -> Self {
        Self {
            tools: RwLock::new(BTreeMap::new()),
            disabled: RwLock::new(Default::default()),
            timeout,
        }
    }

    pub fn register(&self, tool: Arc<dyn Tool>) {
        let name = tool.spec().name;
        self.tools.write().insert(name, tool);
    }

    pub fn register_all(&self, tools: Vec<Arc<dyn Tool>>) {
        for tool in tools {
            self.register(tool);
        }
    }

    pub fn unregister(&self, name: &str) {
        self.tools.write().remove(name);
    }

    /// Remove every tool whose name starts with `prefix`, used when an
    /// integration is disconnected or deleted so its actions stop being callable.
    pub fn unregister_prefix(&self, prefix: &str) -> usize {
        let mut tools = self.tools.write();
        let before = tools.len();
        tools.retain(|name, _| !name.starts_with(prefix));
        before - tools.len()
    }

    pub fn set_enabled(&self, name: &str, enabled: bool) {
        let mut disabled = self.disabled.write();
        if enabled {
            disabled.remove(name);
        } else {
            disabled.insert(name.to_string());
        }
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.tools.read().get(name).cloned()
    }

    pub fn contains(&self, name: &str) -> bool {
        self.tools.read().contains_key(name)
    }

    /// A registry holding only the tools accepted by `keep`. Used to scope a
    /// run to one agent role without touching the shared registry.
    pub fn subset(&self, keep: impl Fn(&str) -> bool) -> ToolRegistry {
        let disabled = self.disabled.read().clone();
        let tools = self.tools.read();
        ToolRegistry {
            tools: RwLock::new(
                tools
                    .iter()
                    .filter(|(name, _)| keep(name.as_str()))
                    .map(|(name, tool)| (name.clone(), tool.clone()))
                    .collect(),
            ),
            disabled: RwLock::new(disabled),
            timeout: self.timeout,
        }
    }

    pub fn specs(&self) -> Vec<ToolSpec> {
        let disabled = self.disabled.read();
        self.tools
            .read()
            .values()
            .map(|tool| tool.spec())
            .filter(|spec| !disabled.contains(&spec.name))
            .collect()
    }

    /// Specs formatted for a provider's tool-calling API.
    pub fn schemas(&self) -> Vec<kaal_ai::ToolSchema> {
        self.specs()
            .into_iter()
            .map(|spec| kaal_ai::ToolSchema {
                name: spec.name,
                description: spec.description,
                input_schema: spec.input_schema,
            })
            .collect()
    }

    pub fn risk_of(&self, name: &str) -> RiskLevel {
        self.get(name)
            .map(|tool| tool.spec().risk)
            .unwrap_or(RiskLevel::Critical)
    }

    /// Execute a tool call, enforcing timeouts and output limits.
    pub async fn execute(&self, ctx: &ToolContext, call: &ToolCall) -> ToolResult {
        let started = Instant::now();
        let Some(tool) = self.get(&call.name) else {
            return ToolResult::failure(
                call.id.clone(),
                call.name.clone(),
                format!("unknown tool `{}`", call.name),
                0,
            );
        };
        if self.disabled.read().contains(&call.name) {
            return ToolResult::failure(
                call.id.clone(),
                call.name.clone(),
                format!("tool `{}` is disabled", call.name),
                0,
            );
        }
        let outcome = tokio::time::timeout(self.timeout, tool.invoke(ctx, call)).await;
        let duration_ms = started.elapsed().as_millis() as u64;
        match outcome {
            Err(_) => ToolResult::failure(
                call.id.clone(),
                call.name.clone(),
                format!("tool timed out after {}s", self.timeout.as_secs()),
                duration_ms,
            ),
            Ok(Err(error)) => ToolResult::failure(
                call.id.clone(),
                call.name.clone(),
                kaal_core::text::redact_secrets(&error.to_string()),
                duration_ms,
            ),
            Ok(Ok(outcome)) => {
                let (content, truncated) = limit_output(&outcome.content, ctx.max_output_chars);
                ToolResult {
                    call_id: call.id.clone(),
                    name: call.name.clone(),
                    ok: true,
                    content: kaal_core::text::redact_secrets(&content),
                    error: None,
                    duration_ms,
                    truncated,
                }
            }
        }
    }
}

fn limit_output(content: &str, max_chars: usize) -> (String, bool) {
    if content.chars().count() <= max_chars {
        (content.to_string(), false)
    } else {
        (
            format!(
                "{}\n…[output truncated at {max_chars} characters]",
                kaal_core::text::truncate_chars(content, max_chars)
            ),
            true,
        )
    }
}

/// Helper for tools to read a required string argument.
pub fn required_str(call: &ToolCall, key: &str) -> Result<String> {
    call.arguments
        .get(key)
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| KaalError::InvalidInput(format!("missing required argument `{key}`")))
}

pub fn optional_str(call: &ToolCall, key: &str) -> Option<String> {
    call.arguments
        .get(key)
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

pub fn optional_u64(call: &ToolCall, key: &str) -> Option<u64> {
    call.arguments.get(key).and_then(|v| v.as_u64())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct EchoTool {
        spec: ToolSpec,
        calls: AtomicUsize,
    }

    #[async_trait]
    impl Tool for EchoTool {
        fn spec(&self) -> ToolSpec {
            self.spec.clone()
        }
        async fn invoke(&self, _ctx: &ToolContext, call: &ToolCall) -> Result<ToolOutcome> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(ToolOutcome::text(format!(
                "echo: {}",
                call.arguments["text"].as_str().unwrap_or_default()
            )))
        }
    }

    fn spec(name: &str) -> ToolSpec {
        ToolSpec {
            name: name.into(),
            description: "test".into(),
            input_schema: serde_json::json!({"type": "object"}),
            category: kaal_core::ToolCategory::System,
            risk: RiskLevel::Low,
            requires_approval: false,
            source: kaal_core::ToolSource::Builtin,
        }
    }

    async fn context() -> ToolContext {
        let dir = std::env::temp_dir().join(format!("kaal-tools-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Arc::new(kaal_storage::Database::open_in_memory().await.unwrap());
        ToolContext::new(
            dir.clone(),
            dir,
            Arc::new(kaal_core::ReqwestTransport::new()),
            Arc::new(MemoryStore::new(db)),
            Arc::new(builtin::MemoryClipboard::default()),
        )
    }

    #[tokio::test]
    async fn registry_executes_and_tracks_calls() {
        let registry = ToolRegistry::default();
        let tool = Arc::new(EchoTool {
            spec: spec("test.echo"),
            calls: AtomicUsize::new(0),
        });
        registry.register(tool.clone());
        let ctx = context().await;
        let result = registry
            .execute(
                &ctx,
                &ToolCall {
                    id: "1".into(),
                    name: "test.echo".into(),
                    arguments: serde_json::json!({"text": "hi"}),
                },
            )
            .await;
        assert!(result.ok);
        assert_eq!(result.content, "echo: hi");
        assert_eq!(tool.calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn unknown_tool_fails_cleanly() {
        let registry = ToolRegistry::default();
        let ctx = context().await;
        let result = registry
            .execute(
                &ctx,
                &ToolCall {
                    id: "1".into(),
                    name: "missing".into(),
                    arguments: serde_json::json!({}),
                },
            )
            .await;
        assert!(!result.ok);
        assert!(result.error.unwrap().contains("unknown tool"));
    }

    #[tokio::test]
    async fn disabled_tools_are_not_executed() {
        let registry = ToolRegistry::default();
        registry.register(Arc::new(EchoTool {
            spec: spec("test.echo"),
            calls: AtomicUsize::new(0),
        }));
        registry.set_enabled("test.echo", false);
        assert!(registry.specs().is_empty());
        let ctx = context().await;
        let result = registry
            .execute(
                &ctx,
                &ToolCall {
                    id: "1".into(),
                    name: "test.echo".into(),
                    arguments: serde_json::json!({"text": "hi"}),
                },
            )
            .await;
        assert!(!result.ok);
        assert!(result.error.unwrap().contains("disabled"));
    }

    #[test]
    fn output_truncation_is_marked() {
        let (out, truncated) = limit_output(&"x".repeat(100), 20);
        assert!(truncated);
        assert!(out.contains("truncated"));
        let (out, truncated) = limit_output("short", 20);
        assert!(!truncated);
        assert_eq!(out, "short");
    }
}
