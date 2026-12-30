use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use kaal_agent::{
    AgentBuilder, AgentConfig, AgentRuntime, AutoApprove, CollectingSink, RunOutcome,
    SteeringController,
};
use kaal_ai::{ChatChunk, ChatOutcome, ChatProvider, ChatRequest, DiscoveredModel, ProviderHealth};
use kaal_core::{
    AgentMode, KaalEvent, ProviderConfig, ProviderId, ProviderKind, Result, TaskStatus, ToolCall,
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
    on_complete: Option<Box<dyn Fn(usize) + Send + Sync>>,
}

impl ScriptedProvider {
    fn new(responses: Vec<ChatOutcome>) -> Arc<Self> {
        Arc::new(Self {
            config: ProviderConfig::new(ProviderKind::OpenAiCompatible, "scripted-nova"),
            responses: Mutex::new(responses),
            prompts: Mutex::new(Vec::new()),
            on_complete: None,
        })
    }

    fn with_hook(
        responses: Vec<ChatOutcome>,
        on_complete: impl Fn(usize) + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            config: ProviderConfig::new(ProviderKind::OpenAiCompatible, "scripted-nova"),
            responses: Mutex::new(responses),
            prompts: Mutex::new(Vec::new()),
            on_complete: Some(Box::new(on_complete)),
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
        let call_index = {
            let mut prompts = self.prompts.lock();
            prompts.push(request.clone());
            prompts.len()
        };
        if let Some(hook) = &self.on_complete {
            hook(call_index);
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
        _sink: &mut (dyn FnMut(ChatChunk) + Send),
    ) -> Result<ChatOutcome> {
        self.complete(request).await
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

async fn setup(
    provider: Arc<ScriptedProvider>,
    config: AgentConfig,
    steering: Option<SteeringController>,
) -> (AgentRuntime, Arc<CollectingSink>, tempfile::TempDir) {
    let db = Arc::new(Database::open_in_memory().await.unwrap());
    let dir = tempfile::tempdir().unwrap();
    let memory = Arc::new(MemoryStore::new(db.clone()));
    let registry = Arc::new(ToolRegistry::default());
    registry.register_all(builtin_tools());
    let tool_context = Arc::new(kaal_tools::test_context(
        dir.path().to_path_buf(),
        memory.clone(),
    ));
    let policy = Arc::new(RwLock::new(PermissionPolicy::default_for(3)));
    let audit: SharedAuditLog = Arc::new(MemoryAuditLog::new());
    let sink = Arc::new(CollectingSink::default());

    let mut builder = AgentBuilder::new(
        provider,
        "test-model",
        registry,
        tool_context,
        policy,
        audit,
        db,
        memory,
    )
    .events(sink.clone())
    .config(config);

    if let Some(ctrl) = steering {
        builder = builder.steering(ctrl);
    }

    (builder.build(), sink, dir)
}

fn tool_outcome(id: &str, name: &str, args: serde_json::Value) -> ChatOutcome {
    ChatOutcome {
        content: String::new(),
        reasoning: None,
        tool_calls: vec![ToolCall {
            id: id.into(),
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
async fn three_identical_non_progressing_turns_stop_with_failure() {
    let call_args = serde_json::json!({"path": "missing.txt"});
    let provider = ScriptedProvider::new(vec![
        tool_outcome("call_1", "fs.read", call_args.clone()),
        tool_outcome("call_2", "fs.read", call_args.clone()),
        tool_outcome("call_3", "fs.read", call_args.clone()),
        ChatOutcome::text("test-model", "should never be reached"),
    ]);

    let config = AgentConfig {
        max_steps: 10,
        max_no_progress_turns: 3,
        ..Default::default()
    };
    let (runtime, sink, _dir) = setup(provider.clone(), config, None).await;

    let outcome = runtime
        .run(
            "keep reading missing file",
            AgentMode::Execute,
            None,
            &AutoApprove,
            CancellationToken::new(),
        )
        .await
        .unwrap();

    match outcome {
        RunOutcome::Failed { task, error } => {
            assert_eq!(task.status, TaskStatus::Failed);
            assert!(
                error.contains("without progress"),
                "expected 'without progress' error, got: {error}"
            );
            assert_eq!(provider.prompts().len(), 3);
        }
        other => panic!("expected Failed due to no progress, got: {other:?}"),
    }

    assert!(
        sink.count_of(|e| matches!(
            e,
            KaalEvent::TaskUpdated { task } if task.status == TaskStatus::Failed
        )) >= 1
    );
}

#[tokio::test]
async fn steering_note_injected_mid_run_appears_in_next_model_request() {
    let steering = SteeringController::new();
    let hook_steering = steering.clone();

    let provider = ScriptedProvider::with_hook(
        vec![
            tool_outcome("call_1", "fs.list", serde_json::json!({"path": "."})),
            ChatOutcome::text("test-model", "Done with steering"),
            ChatOutcome::text("test-model", "VERIFIED: completed"),
        ],
        move |call_index| {
            if call_index == 1 {
                hook_steering.push_steering("focus only on markdown files");
            }
        },
    );

    let (runtime, _sink, _dir) =
        setup(provider.clone(), AgentConfig::default(), Some(steering)).await;

    let outcome = runtime
        .run(
            "inspect workspace",
            AgentMode::Execute,
            None,
            &AutoApprove,
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert!(matches!(outcome, RunOutcome::Completed { .. }));

    let prompts = provider.prompts();
    assert!(prompts.len() >= 2);
    let second_request = &prompts[1];
    assert!(
        second_request.messages.iter().any(|m| {
            m.content
                .contains("[LIVE USER STEERING]: focus only on markdown files")
        }),
        "expected steering note in second model request, got: {:?}",
        second_request.messages
    );
}

#[tokio::test]
async fn pause_and_cancel_cleanly_aborts_without_hanging() {
    let steering = SteeringController::new();
    steering.pause();

    let provider = ScriptedProvider::new(vec![ChatOutcome::text("test-model", "never reached")]);
    let (runtime, _sink, _dir) =
        setup(provider.clone(), AgentConfig::default(), Some(steering)).await;

    let cancel = CancellationToken::new();
    let cancel_trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(30)).await;
        cancel_trigger.cancel();
    });

    let result = tokio::time::timeout(
        Duration::from_secs(2),
        runtime.run(
            "blocked task",
            AgentMode::Execute,
            None,
            &AutoApprove,
            cancel,
        ),
    )
    .await
    .expect("run must not hang when cancelled while paused")
    .unwrap();

    assert!(matches!(result, RunOutcome::Cancelled { .. }));
    assert!(provider.prompts().is_empty());
}
