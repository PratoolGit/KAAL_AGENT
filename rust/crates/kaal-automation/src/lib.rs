//! Scheduled and event-driven automation.

pub mod cron;
pub mod engine;

pub use cron::{CronSchedule, describe};
pub use engine::{
    AutomationEngine, AutomationStore, CancelToken, MemoryAutomationStore, RunReport, Scheduler,
    StepOutcome, evaluate_condition, next_run_for, validate_job,
};

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use async_trait::async_trait;
    use chrono::{Duration, Utc};
    use kaal_ai::testing::MockTransport;
    use kaal_core::{
        AutomationId, AutomationJob, AutomationTrigger, KaalError, Result, RiskLevel, RunStatus,
        ToolCall, ToolCategory, ToolSource, ToolSpec, WorkflowStep,
    };
    use kaal_tools::{Tool, ToolContext, ToolOutcome, ToolRegistry, builtin::MemoryClipboard};
    use serde_json::{Value, json};

    use super::*;

    struct FlakyTool {
        failures_left: Arc<AtomicU32>,
        calls: Arc<AtomicU32>,
    }

    #[async_trait]
    impl Tool for FlakyTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "test.flaky".into(),
                description: "Fails a configured number of times".into(),
                input_schema: json!({"type": "object", "properties": {"value": {"type": "string"}}}),
                category: ToolCategory::System,
                risk: RiskLevel::Low,
                requires_approval: false,
                source: ToolSource::Builtin,
            }
        }

        async fn invoke(&self, _ctx: &ToolContext, call: &ToolCall) -> Result<ToolOutcome> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self
                .failures_left
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .is_ok()
            {
                return Err(KaalError::Tool("transient failure".into()));
            }
            let value = call
                .arguments
                .get("value")
                .and_then(|v| v.as_str())
                .unwrap_or("ok");
            Ok(ToolOutcome::text(value.to_string()))
        }
    }

    struct EchoTool;

    #[async_trait]
    impl Tool for EchoTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "test.echo".into(),
                description: "Echoes input".into(),
                input_schema: json!({"type": "object"}),
                category: ToolCategory::System,
                risk: RiskLevel::Low,
                requires_approval: false,
                source: ToolSource::Builtin,
            }
        }

        async fn invoke(&self, _ctx: &ToolContext, call: &ToolCall) -> Result<ToolOutcome> {
            Ok(ToolOutcome::text(
                call.arguments
                    .get("value")
                    .and_then(|v: &Value| v.as_str())
                    .unwrap_or("")
                    .to_string(),
            ))
        }
    }

    async fn harness() -> (
        Arc<AutomationEngine>,
        Arc<MemoryAutomationStore>,
        Arc<ToolRegistry>,
    ) {
        let dir = std::env::temp_dir().join(format!("kaal-auto-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Arc::new(kaal_storage::Database::open_in_memory().await.unwrap());
        let context = Arc::new(ToolContext::new(
            dir.clone(),
            dir,
            MockTransport::new(vec![]),
            Arc::new(kaal_memory::MemoryStore::new(db)),
            Arc::new(MemoryClipboard::default()),
        ));
        let registry = Arc::new(ToolRegistry::default());
        let store = Arc::new(MemoryAutomationStore::default());
        let engine = AutomationEngine::new(registry.clone(), context, store.clone());
        (engine, store, registry)
    }

    fn job(steps: Vec<WorkflowStep>, trigger: AutomationTrigger) -> AutomationJob {
        AutomationJob {
            id: AutomationId::new(),
            name: "Test job".into(),
            description: None,
            trigger,
            steps,
            enabled: true,
            last_run_at: None,
            next_run_at: None,
            last_status: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    fn step(id: &str, tool: &str, arguments: Value, condition: Option<&str>) -> WorkflowStep {
        WorkflowStep {
            id: id.into(),
            title: format!("step {id}"),
            tool: tool.into(),
            arguments,
            condition: condition.map(str::to_string),
            retries: 0,
            continue_on_error: false,
        }
    }

    #[tokio::test]
    async fn runs_steps_in_order_and_records_history() {
        let (engine, store, registry) = harness().await;
        registry.register(Arc::new(EchoTool));
        let job = job(
            vec![
                step("a", "test.echo", json!({"value": "first"}), None),
                step("b", "test.echo", json!({"value": "second"}), None),
            ],
            AutomationTrigger::Manual,
        );
        let report = engine.run_job(&job, &CancelToken::new()).await.unwrap();
        assert_eq!(report.run.status, RunStatus::Succeeded);
        assert_eq!(report.steps.len(), 2);
        assert_eq!(report.steps[0].output, "first");
        assert_eq!(report.steps[1].output, "second");
        let history = store.runs(&job.id.as_uuid().to_string(), 10).await.unwrap();
        assert_eq!(history.len(), 1);
    }

    #[tokio::test]
    async fn conditions_skip_steps() {
        let (engine, _store, registry) = harness().await;
        registry.register(Arc::new(EchoTool));
        let job = job(
            vec![
                step("a", "test.echo", json!({"value": "deploy ok"}), None),
                step(
                    "b",
                    "test.echo",
                    json!({"value": "rolled back"}),
                    Some("contains(\"failed\")"),
                ),
            ],
            AutomationTrigger::Manual,
        );
        let report = engine.run_job(&job, &CancelToken::new()).await.unwrap();
        assert!(report.steps[1].skipped);
        assert_eq!(report.run.status, RunStatus::Succeeded);
    }

    #[tokio::test]
    async fn retries_recover_from_transient_failures() {
        let (engine, _store, registry) = harness().await;
        let calls = Arc::new(AtomicU32::new(0));
        registry.register(Arc::new(FlakyTool {
            failures_left: Arc::new(AtomicU32::new(2)),
            calls: calls.clone(),
        }));
        let mut flaky = step("a", "test.flaky", json!({"value": "recovered"}), None);
        flaky.retries = 2;
        let job = job(vec![flaky], AutomationTrigger::Manual);
        let report = engine.run_job(&job, &CancelToken::new()).await.unwrap();
        assert_eq!(report.run.status, RunStatus::Succeeded);
        assert_eq!(report.steps[0].attempts, 3);
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn failures_stop_the_run_unless_continue_on_error() {
        let (engine, _store, registry) = harness().await;
        registry.register(Arc::new(FlakyTool {
            failures_left: Arc::new(AtomicU32::new(10)),
            calls: Arc::new(AtomicU32::new(0)),
        }));
        registry.register(Arc::new(EchoTool));
        let job = job(
            vec![
                step("a", "test.flaky", json!({}), None),
                step("b", "test.echo", json!({"value": "never"}), None),
            ],
            AutomationTrigger::Manual,
        );
        let report = engine.run_job(&job, &CancelToken::new()).await.unwrap();
        assert_eq!(report.run.status, RunStatus::Failed);
        assert_eq!(report.steps.len(), 1);
        assert!(report.run.error.unwrap().contains("failed"));
    }

    #[tokio::test]
    async fn cancellation_stops_the_run() {
        let (engine, _store, registry) = harness().await;
        registry.register(Arc::new(EchoTool));
        let job = job(
            vec![
                step("a", "test.echo", json!({"value": "one"}), None),
                step("b", "test.echo", json!({"value": "two"}), None),
            ],
            AutomationTrigger::Manual,
        );
        let cancel = CancelToken::new();
        cancel.cancel();
        let report = engine.run_job(&job, &cancel).await.unwrap();
        assert_eq!(report.run.status, RunStatus::Cancelled);
        assert!(report.steps.is_empty());
    }

    #[tokio::test]
    async fn scheduler_runs_due_jobs_once() {
        let (engine, store, registry) = harness().await;
        registry.register(Arc::new(EchoTool));
        let mut job = job(
            vec![step("a", "test.echo", json!({"value": "tick"}), None)],
            AutomationTrigger::Schedule {
                cron: "* * * * *".into(),
                timezone: None,
            },
        );
        job.next_run_at = Some(Utc::now() - Duration::seconds(5));
        store.save_job(&job).await.unwrap();
        let scheduler = Scheduler::new(engine.clone());
        assert_eq!(scheduler.tick().await.unwrap(), 1);
        // next_run_at moved forward, so an immediate second tick does nothing.
        assert_eq!(scheduler.tick().await.unwrap(), 0);
        let stored = store.jobs().await.unwrap();
        assert_eq!(stored[0].last_status, Some(RunStatus::Succeeded));
        assert!(stored[0].next_run_at.unwrap() > Utc::now());
    }

    #[tokio::test]
    async fn event_jobs_fire_on_matching_events() {
        let (engine, store, registry) = harness().await;
        registry.register(Arc::new(EchoTool));
        store
            .save_job(&job(
                vec![step("a", "test.echo", json!({"value": "event"}), None)],
                AutomationTrigger::Event {
                    source: "github".into(),
                    key: "issues.opened".into(),
                },
            ))
            .await
            .unwrap();
        let scheduler = Scheduler::new(engine);
        assert_eq!(scheduler.dispatch_event("github", "push").await.unwrap(), 0);
        assert_eq!(
            scheduler
                .dispatch_event("github", "issues.opened")
                .await
                .unwrap(),
            1
        );
    }

    #[test]
    fn conditions_parse_safely() {
        assert!(evaluate_condition("contains(\"ok\")", "all ok"));
        assert!(!evaluate_condition("contains(\"ok\")", "bad"));
        assert!(evaluate_condition("not contains(\"ok\")", "bad"));
        assert!(evaluate_condition("equals(\"exact\")", "exact"));
        assert!(evaluate_condition("starts_with(\"pre\")", "prefix"));
        assert!(evaluate_condition("empty", "  "));
        assert!(evaluate_condition("not_empty", "x"));
        assert!(!evaluate_condition("nonsense", "x"));
    }

    #[test]
    fn job_validation_rejects_incomplete_jobs() {
        let mut job = job(Vec::new(), AutomationTrigger::Manual);
        assert!(validate_job(&job).is_err());
        job.steps.push(step("a", "test.echo", json!({}), None));
        assert!(validate_job(&job).is_ok());
        job.name = " ".into();
        assert!(validate_job(&job).is_err());
        job.name = "ok".into();
        job.trigger = AutomationTrigger::Schedule {
            cron: "bad cron".into(),
            timezone: None,
        };
        assert!(validate_job(&job).is_err());
    }
}
