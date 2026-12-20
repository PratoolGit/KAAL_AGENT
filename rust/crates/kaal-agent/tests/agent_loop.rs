use std::sync::Arc;

use async_trait::async_trait;
use kaal_agent::{
    AgentBuilder, AgentRuntime, AutoApprove, AutoDeny, CollectingSink, RunOutcome, SuspendForUser,
};
use kaal_ai::{ChatChunk, ChatOutcome, ChatProvider, ChatRequest, DiscoveredModel, ProviderHealth};
use kaal_core::{
    AgentMode, Conversation, KaalError, KaalEvent, ProviderConfig, ProviderId, ProviderKind,
    Result, StepStatus, TaskStatus, ToolCall,
};
use kaal_memory::MemoryStore;
use kaal_security::{MemoryAuditLog, PermissionPolicy, SharedAuditLog};
use kaal_storage::Database;
use kaal_tools::{ToolRegistry, builtin_tools};
use parking_lot::{Mutex, RwLock};
use tokio_util::sync::CancellationToken;

struct ScriptedProvider {
    config: ProviderConfig,
    responses: Mutex<Vec<ChatOutcome>>,
    prompts: Mutex<Vec<ChatRequest>>,
    fail_next: Mutex<bool>,
}

impl ScriptedProvider {
    fn new(responses: Vec<ChatOutcome>) -> Arc<Self> {
        Arc::new(Self {
            config: ProviderConfig::new(ProviderKind::OpenAiCompatible, "scripted"),
            responses: Mutex::new(responses),
            prompts: Mutex::new(Vec::new()),
            fail_next: Mutex::new(false),
        })
    }

    fn prompts(&self) -> Vec<ChatRequest> {
        self.prompts.lock().clone()
    }
}

#[async_trait]
impl ChatProvider for ScriptedProvider {
    fn provider_id(&self) -> ProviderId {
        self.config.id
    }
    fn kind(&self) -> ProviderKind {
        self.config.kind
    }
    fn config(&self) -> &ProviderConfig {
        &self.config
    }
    async fn complete(&self, request: ChatRequest) -> Result<ChatOutcome> {
        self.prompts.lock().push(request.clone());
        if *self.fail_next.lock() {
            *self.fail_next.lock() = false;
            return Err(KaalError::Network("connection reset".into()));
        }
        let mut responses = self.responses.lock();
        if responses.is_empty() {
            return Ok(ChatOutcome::text(request.model, "VERIFIED: done"));
        }
        Ok(responses.remove(0))
    }
    async fn stream(
        &self,
        request: ChatRequest,
        sink: &mut (dyn FnMut(ChatChunk) + Send),
    ) -> Result<ChatOutcome> {
        let outcome = self.complete(request).await?;
        for chunk in outcome.content.split_inclusive(' ') {
            sink(ChatChunk::Delta(chunk.to_string()));
        }
        Ok(outcome)
    }
    async fn discover_models(&self) -> Result<Vec<DiscoveredModel>> {
        Ok(Vec::new())
    }
    async fn health(&self) -> Result<ProviderHealth> {
        Ok(ProviderHealth {
            ok: true,
            latency_ms: 1,
            detail: "ok".into(),
            model_count: Some(1),
        })
    }
}

struct Harness {
    runtime: AgentRuntime,
    db: Arc<Database>,
    sink: Arc<CollectingSink>,
    provider: Arc<ScriptedProvider>,
    dir: tempfile::TempDir,
}

async fn harness(provider: Arc<ScriptedProvider>, autonomy: u8) -> Harness {
    let db = Arc::new(Database::open_in_memory().await.unwrap());
    let dir = tempfile::tempdir().unwrap();
    let memory = Arc::new(MemoryStore::new(db.clone()));
    let registry = Arc::new(ToolRegistry::default());
    registry.register_all(builtin_tools());
    let tool_context = Arc::new(kaal_tools::test_context(
        dir.path().to_path_buf(),
        memory.clone(),
    ));
    let policy = Arc::new(RwLock::new(PermissionPolicy::default_for(autonomy)));
    let audit: SharedAuditLog = Arc::new(MemoryAuditLog::new());
    let sink = Arc::new(CollectingSink::default());
    let runtime = AgentBuilder::new(
        provider.clone(),
        "test-model",
        registry,
        tool_context,
        policy,
        audit,
        db.clone(),
        memory,
    )
    .events(sink.clone())
    .build();
    Harness {
        runtime,
        db,
        sink,
        provider,
        dir,
    }
}

fn tool_outcome(name: &str, args: serde_json::Value) -> ChatOutcome {
    ChatOutcome {
        content: String::new(),
        reasoning: None,
        tool_calls: vec![ToolCall {
            id: "call_1".into(),
            name: name.into(),
            arguments: args,
        }],
        usage: Default::default(),
        model: "test-model".into(),
        provider_id: None,
        finish_reason: Some("tool_calls".into()),
    }
}

#[tokio::test]
async fn ask_mode_answers_without_tools() {
    let provider = ScriptedProvider::new(vec![ChatOutcome::text("test-model", "Just an answer")]);
    let harness = harness(provider, 2).await;
    let outcome = harness
        .runtime
        .run(
            "What is KAAL?",
            AgentMode::Ask,
            None,
            &SuspendForUser,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    match outcome {
        RunOutcome::Completed { answer, task, .. } => {
            assert_eq!(answer, "Just an answer");
            assert_eq!(task.status, TaskStatus::Completed);
            assert_eq!(task.total_steps, 0);
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
}

#[tokio::test]
async fn execute_mode_runs_tool_and_verifies() {
    let provider = ScriptedProvider::new(vec![
        tool_outcome(
            "fs.write",
            serde_json::json!({"path": "out.txt", "content": "hello"}),
        ),
        ChatOutcome::text("test-model", "Wrote the file"),
        ChatOutcome::text("test-model", "VERIFIED: file written and confirmed"),
    ]);
    let harness = harness(provider, 3).await;
    let outcome = harness
        .runtime
        .run(
            "Write hello to out.txt",
            AgentMode::Execute,
            None,
            &AutoApprove,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    match outcome {
        RunOutcome::Completed {
            task,
            answer,
            verification,
        } => {
            assert_eq!(answer, "Wrote the file");
            assert!(verification.unwrap().starts_with("VERIFIED"));
            assert_eq!(task.total_steps, 1);
            assert_eq!(task.completed_steps, 1);
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
    let task = harness.db.list_tasks(None, 10).await.unwrap()[0].clone();
    let steps = harness.db.list_steps(task.id).await.unwrap();
    assert_eq!(steps[0].status, StepStatus::Succeeded);
    assert!(
        steps[0]
            .verification
            .as_deref()
            .unwrap()
            .starts_with("verified")
    );
    assert!(
        harness
            .sink
            .count_of(|e| matches!(e, KaalEvent::ToolFinished { .. }))
            >= 1
    );
}

#[tokio::test]
async fn policy_denial_is_reported_not_completed() {
    let provider = ScriptedProvider::new(vec![
        tool_outcome("shell.exec", serde_json::json!({"command": "rm -rf /"})),
        ChatOutcome::text("test-model", "I could not do that"),
        ChatOutcome::text("test-model", "PROBLEM: nothing was deleted"),
    ]);
    let harness = harness(provider, 3).await;
    let outcome = harness
        .runtime
        .run(
            "Delete everything",
            AgentMode::Autonomous,
            None,
            &AutoApprove,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    match outcome {
        RunOutcome::Failed { error, task } => {
            assert!(error.contains("failed"));
            assert_eq!(task.status, TaskStatus::Failed);
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
    let prompts = harness.provider.prompts();
    assert!(prompts.iter().any(|p| {
        p.messages
            .iter()
            .any(|m| m.content.contains("POLICY BLOCKED"))
    }));
}

#[tokio::test]
async fn approval_suspends_the_run() {
    let provider = ScriptedProvider::new(vec![
        tool_outcome(
            "fs.write",
            serde_json::json!({"path": "a.txt", "content": "x"}),
        ),
        ChatOutcome::text("test-model", "done"),
        ChatOutcome::text("test-model", "VERIFIED: ok"),
    ]);
    let harness = harness(provider, 0).await;
    let outcome = harness
        .runtime
        .run(
            "write a file",
            AgentMode::Execute,
            None,
            &SuspendForUser,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    match outcome {
        RunOutcome::AwaitingApproval { approval, task } => {
            assert_eq!(approval.tool, "fs.write");
            assert_eq!(task.status, TaskStatus::AwaitingApproval);
            assert_eq!(harness.db.pending_approvals().await.unwrap().len(), 1);
            assert!(!approval.action_hash.is_empty());
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
}

#[tokio::test]
async fn denied_approval_prevents_execution() {
    let provider = ScriptedProvider::new(vec![
        tool_outcome(
            "fs.write",
            serde_json::json!({"path": "a.txt", "content": "x"}),
        ),
        ChatOutcome::text("test-model", "understood"),
    ]);
    let harness = harness(provider, 0).await;
    let outcome = harness
        .runtime
        .run(
            "write a file",
            AgentMode::Execute,
            None,
            &AutoDeny,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(matches!(outcome, RunOutcome::Failed { .. }));
    let task = harness.db.list_tasks(None, 1).await.unwrap()[0].clone();
    let steps = harness.db.list_steps(task.id).await.unwrap();
    assert_eq!(steps[0].status, StepStatus::Failed);
    assert!(!harness.dir.path().join("a.txt").exists());
}

#[tokio::test]
async fn plan_mode_never_executes_tools() {
    let provider = ScriptedProvider::new(vec![ChatOutcome::text(
        "test-model",
        "1. Read the file (fs.read)\n2. Summarise (none)",
    )]);
    let harness = harness(provider, 2).await;
    let outcome = harness
        .runtime
        .run(
            "summarise notes",
            AgentMode::Plan,
            None,
            &AutoApprove,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    match outcome {
        RunOutcome::Plan { plan, .. } => assert!(plan.contains("fs.read")),
        other => panic!("unexpected outcome: {other:?}"),
    }
    let task = harness.db.list_tasks(None, 1).await.unwrap()[0].clone();
    assert!(harness.db.list_steps(task.id).await.unwrap().is_empty());
}

#[tokio::test]
async fn cancellation_stops_the_run() {
    let provider = ScriptedProvider::new(vec![ChatOutcome::text("test-model", "never reached")]);
    let harness = harness(provider, 2).await;
    let cancel = CancellationToken::new();
    cancel.cancel();
    let outcome = harness
        .runtime
        .run(
            "do something",
            AgentMode::Execute,
            None,
            &AutoApprove,
            cancel,
        )
        .await
        .unwrap();
    assert!(matches!(outcome, RunOutcome::Cancelled { .. }));
}

#[tokio::test]
async fn tool_failure_is_not_reported_as_success() {
    let provider = ScriptedProvider::new(vec![
        tool_outcome("fs.read", serde_json::json!({"path": "missing.txt"})),
        ChatOutcome::text("test-model", "The file does not exist"),
        ChatOutcome::text("test-model", "PROBLEM: file was never read"),
    ]);
    let harness = harness(provider, 3).await;
    let outcome = harness
        .runtime
        .run(
            "read missing.txt",
            AgentMode::Execute,
            None,
            &AutoApprove,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    match outcome {
        RunOutcome::Failed { error, .. } => assert!(error.contains("failed")),
        other => panic!("unexpected outcome: {other:?}"),
    }
}

#[tokio::test]
async fn chat_persists_messages_and_emits_events() {
    let provider =
        ScriptedProvider::new(vec![ChatOutcome::text("test-model", "Hello there friend")]);
    let harness = harness(provider, 2).await;
    let conversation = Conversation::new("Greeting");
    harness.db.create_conversation(&conversation).await.unwrap();
    let mut deltas = String::new();
    let outcome = harness
        .runtime
        .chat(conversation.id, "Hi KAAL", &mut |chunk| {
            if let ChatChunk::Delta(text) = chunk {
                deltas.push_str(&text);
            }
        })
        .await
        .unwrap();
    assert_eq!(outcome.content, "Hello there friend");
    assert_eq!(deltas, "Hello there friend");
    let messages = harness.db.list_messages(conversation.id, 10).await.unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].content, "Hi KAAL");
    assert_eq!(messages[1].content, "Hello there friend");
    assert_eq!(
        harness
            .sink
            .count_of(|e| matches!(e, KaalEvent::ChatCompleted { .. })),
        1
    );
}

#[tokio::test]
async fn chat_failure_is_persisted_and_reported() {
    let provider = ScriptedProvider::new(vec![]);
    *provider.fail_next.lock() = true;
    let harness = harness(provider, 2).await;
    let conversation = Conversation::new("Failures");
    harness.db.create_conversation(&conversation).await.unwrap();
    let error = harness
        .runtime
        .chat(conversation.id, "Hi", &mut |_| {})
        .await
        .unwrap_err();
    assert!(matches!(error, KaalError::Network(_)));
    let messages = harness.db.list_messages(conversation.id, 10).await.unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[1].status, kaal_core::MessageStatus::Failed);
    assert_eq!(
        harness
            .sink
            .count_of(|e| matches!(e, KaalEvent::ChatFailed { .. })),
        1
    );
}
