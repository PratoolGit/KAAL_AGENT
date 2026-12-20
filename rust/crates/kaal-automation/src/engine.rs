//! Automation engine: sequential workflow execution with conditions, retries,
//! cancellation and persisted run history.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use kaal_core::{
    AutomationJob, AutomationRun, AutomationTrigger, KaalError, Result, RunStatus, ToolCall,
    WorkflowStep,
};
use kaal_tools::{ToolContext, ToolRegistry};
use serde_json::{Value, json};

use crate::cron::CronSchedule;

/// Persistence for jobs and runs. The desktop app backs this with SQLite; the
/// default keeps everything in memory so the engine is usable standalone.
#[async_trait]
pub trait AutomationStore: Send + Sync {
    async fn jobs(&self) -> Result<Vec<AutomationJob>>;
    async fn save_job(&self, job: &AutomationJob) -> Result<()>;
    async fn delete_job(&self, id: &str) -> Result<()>;
    async fn record_run(&self, run: &AutomationRun) -> Result<()>;
    async fn runs(&self, job_id: &str, limit: usize) -> Result<Vec<AutomationRun>>;
}

#[derive(Default)]
pub struct MemoryAutomationStore {
    jobs: parking_lot::RwLock<Vec<AutomationJob>>,
    runs: parking_lot::RwLock<Vec<AutomationRun>>,
}

#[async_trait]
impl AutomationStore for MemoryAutomationStore {
    async fn jobs(&self) -> Result<Vec<AutomationJob>> {
        Ok(self.jobs.read().clone())
    }

    async fn save_job(&self, job: &AutomationJob) -> Result<()> {
        let mut jobs = self.jobs.write();
        match jobs.iter_mut().find(|existing| existing.id == job.id) {
            Some(existing) => *existing = job.clone(),
            None => jobs.push(job.clone()),
        }
        Ok(())
    }

    async fn delete_job(&self, id: &str) -> Result<()> {
        self.jobs
            .write()
            .retain(|job| job.id.as_uuid().to_string() != id);
        Ok(())
    }

    async fn record_run(&self, run: &AutomationRun) -> Result<()> {
        self.runs.write().push(run.clone());
        Ok(())
    }

    async fn runs(&self, job_id: &str, limit: usize) -> Result<Vec<AutomationRun>> {
        let mut runs: Vec<AutomationRun> = self
            .runs
            .read()
            .iter()
            .filter(|run| run.job_id.as_uuid().to_string() == job_id)
            .cloned()
            .collect();
        runs.sort_by_key(|run| std::cmp::Reverse(run.started_at));
        runs.truncate(limit);
        Ok(runs)
    }
}

/// Cancellation handle shared with the UI.
#[derive(Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone)]
pub struct StepOutcome {
    pub step_id: String,
    pub title: String,
    pub success: bool,
    pub skipped: bool,
    pub output: String,
    pub error: Option<String>,
    pub attempts: u32,
}

#[derive(Debug, Clone)]
pub struct RunReport {
    pub run: AutomationRun,
    pub steps: Vec<StepOutcome>,
}

pub struct AutomationEngine {
    pub registry: Arc<ToolRegistry>,
    pub context: Arc<ToolContext>,
    pub store: Arc<dyn AutomationStore>,
}

impl AutomationEngine {
    pub fn new(
        registry: Arc<ToolRegistry>,
        context: Arc<ToolContext>,
        store: Arc<dyn AutomationStore>,
    ) -> Arc<Self> {
        Arc::new(Self {
            registry,
            context,
            store,
        })
    }

    pub async fn run_job(&self, job: &AutomationJob, cancel: &CancelToken) -> Result<RunReport> {
        let mut run = AutomationRun {
            id: kaal_core::RunId::new(),
            job_id: job.id,
            status: RunStatus::Running,
            started_at: Utc::now(),
            finished_at: None,
            output: None,
            error: None,
        };
        let mut steps = Vec::new();
        let mut outputs: Vec<Value> = Vec::new();
        let mut last_output = String::new();

        for step in &job.steps {
            if cancel.is_cancelled() {
                run.status = RunStatus::Cancelled;
                break;
            }
            if let Some(condition) = &step.condition {
                if !evaluate_condition(condition, &last_output) {
                    steps.push(StepOutcome {
                        step_id: step.id.clone(),
                        title: step.title.clone(),
                        success: true,
                        skipped: true,
                        output: String::new(),
                        error: None,
                        attempts: 0,
                    });
                    continue;
                }
            }
            let outcome = self.execute_step(step, cancel).await;
            last_output = outcome.output.clone();
            outputs.push(json!({
                "step": step.id,
                "success": outcome.success,
                "output": outcome.output
            }));
            let failed = !outcome.success;
            steps.push(outcome);
            if failed && !step.continue_on_error {
                run.status = RunStatus::Failed;
                let cause = steps
                    .last()
                    .and_then(|s| s.error.clone())
                    .unwrap_or_else(|| "unknown error".into());
                run.error = Some(format!("step `{}` failed: {cause}", step.title));
                break;
            }
        }

        if run.status == RunStatus::Running {
            run.status = RunStatus::Succeeded;
        }
        run.finished_at = Some(Utc::now());
        run.output = Some(
            serde_json::to_string_pretty(&json!({
                "steps": steps.iter().map(|s| json!({
                    "id": s.step_id,
                    "title": s.title,
                    "success": s.success,
                    "skipped": s.skipped,
                    "attempts": s.attempts,
                    "output": s.output
                })).collect::<Vec<_>>(),
                "outputs": outputs
            }))
            .unwrap_or_default(),
        );
        self.store.record_run(&run).await?;
        Ok(RunReport { run, steps })
    }

    async fn execute_step(&self, step: &WorkflowStep, cancel: &CancelToken) -> StepOutcome {
        let attempts_allowed = step.retries.saturating_add(1).max(1);
        let mut last_error = None;
        for attempt in 1..=attempts_allowed {
            if cancel.is_cancelled() {
                return StepOutcome {
                    step_id: step.id.clone(),
                    title: step.title.clone(),
                    success: false,
                    skipped: false,
                    output: String::new(),
                    error: Some("cancelled".into()),
                    attempts: attempt,
                };
            }
            let call = ToolCall {
                id: format!("{}-{}", step.id, attempt),
                name: step.tool.clone(),
                arguments: step.arguments.clone(),
            };
            let result = self.registry.execute(&self.context, &call).await;
            if result.ok {
                return StepOutcome {
                    step_id: step.id.clone(),
                    title: step.title.clone(),
                    success: true,
                    skipped: false,
                    output: result.content,
                    error: None,
                    attempts: attempt,
                };
            }
            last_error = Some(result.error.unwrap_or_else(|| "tool failed".into()));
            if attempt < attempts_allowed {
                tokio::time::sleep(Duration::from_millis(250 * attempt as u64)).await;
            }
        }
        StepOutcome {
            step_id: step.id.clone(),
            title: step.title.clone(),
            success: false,
            skipped: false,
            output: String::new(),
            error: last_error,
            attempts: attempts_allowed,
        }
    }

    /// Run a job and update its `last_run_at` / `next_run_at` bookkeeping.
    pub async fn run_and_persist(
        &self,
        job: &mut AutomationJob,
        cancel: &CancelToken,
    ) -> Result<RunReport> {
        let report = self.run_job(job, cancel).await?;
        job.last_run_at = Some(report.run.started_at);
        job.last_status = Some(report.run.status);
        job.next_run_at = next_run_for(&job.trigger, Utc::now());
        job.updated_at = Utc::now();
        self.store.save_job(job).await?;
        Ok(report)
    }
}

pub fn next_run_for(
    trigger: &AutomationTrigger,
    now: chrono::DateTime<Utc>,
) -> Option<chrono::DateTime<Utc>> {
    match trigger {
        AutomationTrigger::Schedule { cron, .. } => CronSchedule::parse(cron)
            .ok()
            .and_then(|schedule| schedule.next_after(now)),
        _ => None,
    }
}

/// Tiny condition language for steps:
/// `contains("text")`, `not contains("text")`, `equals("text")`,
/// `starts_with("text")`, `empty`, `not_empty`.
pub fn evaluate_condition(condition: &str, value: &str) -> bool {
    let condition = condition.trim();
    let lower = condition.to_ascii_lowercase();
    if lower == "empty" {
        return value.trim().is_empty();
    }
    if lower == "not_empty" || lower == "not empty" {
        return !value.trim().is_empty();
    }
    for (prefix, negate, check) in [
        ("not contains(", true, "contains"),
        ("contains(", false, "contains"),
        ("equals(", false, "equals"),
        ("not equals(", true, "equals"),
        ("starts_with(", false, "starts_with"),
    ] {
        if lower.starts_with(prefix) {
            let inner = condition[prefix.len()..].trim_end_matches(')');
            let needle = inner.trim().trim_matches('"').trim_matches('\'');
            let matched = match check {
                "contains" => value.contains(needle),
                "equals" => value == needle,
                "starts_with" => value.starts_with(needle),
                _ => false,
            };
            return if negate { !matched } else { matched };
        }
    }
    // Unrecognized conditions do not silently pass.
    false
}

/// Tick-based scheduler. Runs due jobs on an interval while the app is open.
pub struct Scheduler {
    engine: Arc<AutomationEngine>,
    running: Arc<AtomicBool>,
    handle: parking_lot::Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl Scheduler {
    pub fn new(engine: Arc<AutomationEngine>) -> Arc<Self> {
        Arc::new(Self {
            engine,
            running: Arc::new(AtomicBool::new(false)),
            handle: parking_lot::Mutex::new(None),
        })
    }

    pub fn start(&self, tick: Duration) {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        let engine = self.engine.clone();
        let running = self.running.clone();
        let handle = tokio::spawn(async move {
            let mut interval = tokio::time::interval(tick);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            while running.load(Ordering::SeqCst) {
                interval.tick().await;
                if let Err(error) = tick_once(&engine).await {
                    tracing::warn!(%error, "automation tick failed");
                }
            }
        });
        *self.handle.lock() = Some(handle);
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(handle) = self.handle.lock().take() {
            handle.abort();
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// One scheduling pass — exposed so tests and the UI can trigger it.
    pub async fn tick(&self) -> Result<usize> {
        tick_once(&self.engine).await
    }

    /// Fire event-triggered jobs (webhooks, integration events).
    pub async fn dispatch_event(&self, source: &str, key: &str) -> Result<usize> {
        let jobs = self.engine.store.jobs().await?;
        let mut fired = 0;
        for mut job in jobs {
            if !job.enabled {
                continue;
            }
            if let AutomationTrigger::Event {
                source: job_source,
                key: job_key,
            } = &job.trigger
            {
                let source_matches = job_source == source || job_source == "*";
                let key_matches = job_key == key || job_key == "*";
                if source_matches && key_matches {
                    let cancel = CancelToken::new();
                    self.engine.run_and_persist(&mut job, &cancel).await?;
                    fired += 1;
                }
            }
        }
        Ok(fired)
    }
}

async fn tick_once(engine: &AutomationEngine) -> Result<usize> {
    let now = Utc::now();
    let jobs = engine.store.jobs().await?;
    let mut ran = 0;
    for mut job in jobs {
        if !job.enabled {
            continue;
        }
        let due = match &job.trigger {
            AutomationTrigger::Schedule { cron, .. } => {
                let Ok(schedule) = CronSchedule::parse(cron) else {
                    continue;
                };
                match job.next_run_at {
                    Some(next) => next <= now,
                    None => schedule.matches(&now),
                }
            }
            _ => false,
        };
        if due {
            let cancel = CancelToken::new();
            engine.run_and_persist(&mut job, &cancel).await?;
            ran += 1;
        }
    }
    Ok(ran)
}

/// Validate a job definition before saving.
pub fn validate_job(job: &AutomationJob) -> Result<()> {
    if job.name.trim().is_empty() {
        return Err(KaalError::InvalidInput(
            "automation name is required".into(),
        ));
    }
    if job.steps.is_empty() {
        return Err(KaalError::InvalidInput(
            "an automation needs at least one step".into(),
        ));
    }
    if let AutomationTrigger::Schedule { cron, .. } = &job.trigger {
        CronSchedule::parse(cron)?;
    }
    for step in &job.steps {
        if step.tool.trim().is_empty() {
            return Err(KaalError::InvalidInput(format!(
                "step `{}` has no tool",
                step.title
            )));
        }
    }
    Ok(())
}
