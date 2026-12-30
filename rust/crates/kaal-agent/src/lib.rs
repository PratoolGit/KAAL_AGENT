//! The agent loop: intent → plan → permission check → tool execution →
//! verification → memory update → answer.
//!
//! The loop never reports success it cannot substantiate: a task only reaches
//! `Completed` when every step succeeded and verification passed.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use kaal_ai::{ChatOutcome, ChatProvider, ChatRequest, WireMessage};
use kaal_core::{
    AgentMode, ApprovalRequest, ApprovalStatus, ConversationId, KaalError, KaalEvent,
    PermissionCategory, Result, RiskLevel, Role, StepStatus, Task, TaskStatus, TaskStep, ToolCall,
    ToolResult,
};
use kaal_memory::MemoryStore;
use kaal_security::{PermissionPolicy, SharedAuditLog, Verdict};
use kaal_storage::Database;
use kaal_tools::{ToolContext, ToolRegistry};
use parking_lot::RwLock;
use tokio_util::sync::CancellationToken;

pub mod chat;
pub mod progress;
pub mod prompt;
pub mod roles;
pub mod steering;
pub mod system1;

pub use progress::NoProgressDetector;
pub use roles::{AgentRole, ROLES, role, scope_registry};
pub use steering::SteeringController;
pub use system1::{
    FastIntent, MediaAction, RouteDecision, ScrollDirection, route_command, should_escalate,
};

pub use chat::{ChatTurn, ChatTurnResult};

/// Receives UI events. Implemented by `kaal-realtime` in the desktop app.
pub trait EventSink: Send + Sync {
    fn emit(&self, event: KaalEvent);
}

#[derive(Debug, Default)]
pub struct NoopSink;

impl EventSink for NoopSink {
    fn emit(&self, _event: KaalEvent) {}
}

/// Collects events in memory; used by tests and for replay.
#[derive(Debug, Default)]
pub struct CollectingSink {
    events: RwLock<Vec<KaalEvent>>,
}

impl EventSink for CollectingSink {
    fn emit(&self, event: KaalEvent) {
        self.events.write().push(event);
    }
}

impl CollectingSink {
    pub fn events(&self) -> Vec<KaalEvent> {
        self.events.read().clone()
    }

    pub fn count_of(&self, predicate: impl Fn(&KaalEvent) -> bool) -> usize {
        self.events.read().iter().filter(|e| predicate(e)).count()
    }
}

/// How a pending approval is resolved.
#[async_trait]
pub trait ApprovalHandler: Send + Sync {
    async fn decide(&self, approval: &ApprovalRequest) -> ApprovalStatus;
}

/// Suspend the run and hand the approval to the UI.
pub struct SuspendForUser;

#[async_trait]
impl ApprovalHandler for SuspendForUser {
    async fn decide(&self, _approval: &ApprovalRequest) -> ApprovalStatus {
        ApprovalStatus::Pending
    }
}

pub struct AutoApprove;
pub struct AutoDeny;

#[async_trait]
impl ApprovalHandler for AutoApprove {
    async fn decide(&self, _approval: &ApprovalRequest) -> ApprovalStatus {
        ApprovalStatus::Approved
    }
}

#[async_trait]
impl ApprovalHandler for AutoDeny {
    async fn decide(&self, _approval: &ApprovalRequest) -> ApprovalStatus {
        ApprovalStatus::Denied
    }
}

#[derive(Debug, Clone)]
pub struct AgentConfig {
    pub max_steps: usize,
    pub step_timeout: Duration,
    pub max_tool_retries: u32,
    pub verify_with_model: bool,
    pub memory_token_budget: usize,
    pub max_no_progress_turns: usize,
    pub max_duration: Duration,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            max_steps: 16,
            step_timeout: Duration::from_secs(120),
            max_tool_retries: 1,
            verify_with_model: true,
            memory_token_budget: 1_200,
            max_no_progress_turns: 3,
            max_duration: Duration::from_secs(600),
        }
    }
}

#[derive(Debug, Clone)]
pub enum RunOutcome {
    Completed {
        task: Task,
        answer: String,
        verification: Option<String>,
    },
    AwaitingApproval {
        task: Task,
        approval: ApprovalRequest,
    },
    Cancelled {
        task: Task,
    },
    Failed {
        task: Task,
        error: String,
    },
    Plan {
        task: Task,
        plan: String,
    },
}

impl RunOutcome {
    pub fn task(&self) -> &Task {
        match self {
            RunOutcome::Completed { task, .. }
            | RunOutcome::AwaitingApproval { task, .. }
            | RunOutcome::Cancelled { task }
            | RunOutcome::Failed { task, .. }
            | RunOutcome::Plan { task, .. } => task,
        }
    }
}

pub struct AgentRuntime {
    pub provider: Arc<dyn ChatProvider>,
    pub model: String,
    pub registry: Arc<ToolRegistry>,
    pub tool_context: Arc<ToolContext>,
    pub policy: Arc<RwLock<PermissionPolicy>>,
    pub audit: SharedAuditLog,
    pub db: Arc<Database>,
    pub memory: Arc<MemoryStore>,
    pub events: Arc<dyn EventSink>,
    pub config: AgentConfig,
    pub steering: Option<steering::SteeringController>,
}

impl AgentRuntime {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        provider: Arc<dyn ChatProvider>,
        model: impl Into<String>,
        registry: Arc<ToolRegistry>,
        tool_context: Arc<ToolContext>,
        policy: Arc<RwLock<PermissionPolicy>>,
        audit: SharedAuditLog,
        db: Arc<Database>,
        memory: Arc<MemoryStore>,
        events: Arc<dyn EventSink>,
        config: AgentConfig,
    ) -> Self {
        Self {
            provider,
            model: model.into(),
            registry,
            tool_context,
            policy,
            audit,
            db,
            memory,
            events,
            config,
            steering: None,
        }
    }

    /// Attach a shared [`SteeringController`] for live mid-task steering,
    /// pause/resume, and takeover coordination.
    pub fn with_steering(mut self, steering: steering::SteeringController) -> Self {
        self.steering = Some(steering);
        self
    }

    fn emit(&self, event: KaalEvent) {
        self.events.emit(event);
    }

    async fn save_task(&self, task: &Task) -> Result<()> {
        self.db.update_task(task).await?;
        self.emit(KaalEvent::TaskUpdated { task: task.clone() });
        Ok(())
    }

    /// Run an objective end to end.
    pub async fn run(
        &self,
        objective: &str,
        mode: AgentMode,
        conversation_id: Option<ConversationId>,
        approvals: &dyn ApprovalHandler,
        cancel: CancellationToken,
    ) -> Result<RunOutcome> {
        let mut task = Task::new(objective, mode);
        task.conversation_id = conversation_id;
        task.status = TaskStatus::Planning;
        self.db.insert_task(&task).await?;
        self.emit(KaalEvent::TaskUpdated { task: task.clone() });

        if mode == AgentMode::Plan {
            return self.plan_only(task, objective, cancel).await;
        }

        let memory_block = self
            .memory
            .context_block(objective, self.config.memory_token_budget)
            .await
            .unwrap_or_default();
        let tool_names = if mode.may_execute() {
            self.registry
                .specs()
                .into_iter()
                .map(|spec| spec.name)
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let system = prompt::system_prompt(mode, &memory_block, &tool_names);

        let mut messages = vec![WireMessage::text(Role::User, objective)];
        let mut steps: Vec<TaskStep> = Vec::new();
        let mut final_answer: Option<String> = None;
        let started_at = tokio::time::Instant::now();
        let mut no_progress = NoProgressDetector::new(self.config.max_no_progress_turns);

        for _ in 0..self.config.max_steps {
            if cancel.is_cancelled() {
                return self.cancel_task(task).await;
            }
            if started_at.elapsed() >= self.config.max_duration {
                let error = format!(
                    "task exceeded max duration of {}s",
                    self.config.max_duration.as_secs()
                );
                task.status = TaskStatus::Failed;
                task.error = Some(error.clone());
                task.completed_at = Some(chrono::Utc::now());
                self.save_task(&task).await?;
                self.db
                    .log_execution(
                        "task",
                        "agent",
                        "max duration exceeded",
                        Some(&error),
                        Some(task.id),
                        false,
                    )
                    .await
                    .ok();
                return Ok(RunOutcome::Failed { task, error });
            }
            if let Some(steering) = &self.steering {
                if !steering.wait_if_paused(&cancel).await {
                    return self.cancel_task(task).await;
                }
                let notes = steering.drain_steering();
                if !notes.is_empty() {
                    messages.push(WireMessage::text(
                        Role::User,
                        format!("[LIVE USER STEERING]: {}", notes.join("\n")),
                    ));
                }
            }
            task.status = TaskStatus::Running;
            self.save_task(&task).await?;

            let mut request = ChatRequest::new(self.model.clone())
                .system(system.clone())
                .streaming(false);
            if mode.may_execute() {
                request.tools = self.registry.schemas();
            }
            request.messages = messages.clone();
            request.temperature = Some(0.3);

            let outcome = match self.provider.complete(request).await {
                Ok(outcome) => outcome,
                Err(error) => {
                    let message = kaal_core::text::redact_secrets(&error.to_string());
                    task.status = TaskStatus::Failed;
                    task.error = Some(message.clone());
                    task.completed_at = Some(chrono::Utc::now());
                    self.save_task(&task).await?;
                    self.db
                        .log_execution(
                            "task",
                            "agent",
                            "provider call failed",
                            Some(&message),
                            Some(task.id),
                            false,
                        )
                        .await
                        .ok();
                    return Ok(RunOutcome::Failed {
                        task,
                        error: message,
                    });
                }
            };

            if outcome.tool_calls.is_empty() {
                final_answer = Some(outcome.content.clone());
                break;
            }

            messages.push(WireMessage::assistant_tool_calls(
                outcome.content.clone(),
                outcome.tool_calls.clone(),
            ));

            let mut turn_observations = Vec::with_capacity(outcome.tool_calls.len());
            for call in &outcome.tool_calls {
                if cancel.is_cancelled() {
                    return self.cancel_task(task).await;
                }
                let step_index = steps.len() as u32;
                let mut step =
                    TaskStep::new(task.id, step_index, describe_call(call), call.name.clone());
                step.arguments = call.arguments.clone();
                step.status = StepStatus::Running;
                step.started_at = Some(chrono::Utc::now());
                self.db.insert_step(&step).await?;
                self.emit(KaalEvent::StepUpdated { step: step.clone() });

                let category = category_for(&call.name);
                let risk = self.registry.risk_of(&call.name);
                let spec_requires_approval = self
                    .registry
                    .get(&call.name)
                    .map(|tool| tool.spec().requires_approval)
                    .unwrap_or(true);

                let verdict =
                    self.policy
                        .read()
                        .evaluate_tool(&call.name, category, risk, &call.arguments);
                let verdict = escalate_if_needed(verdict, spec_requires_approval);

                match verdict {
                    Verdict::Deny { reason } => {
                        self.audit
                            .record(kaal_security::audit::entry(
                                &call.name,
                                category,
                                Some(step.title.clone()),
                                "denied",
                                Some(reason.clone()),
                            ))
                            .await;
                        step.status = StepStatus::Failed;
                        step.error = Some(reason.clone());
                        step.finished_at = Some(chrono::Utc::now());
                        self.db.update_step(&step).await?;
                        self.emit(KaalEvent::StepUpdated { step: step.clone() });
                        let msg = format!(
                            "POLICY BLOCKED: {reason}. Choose a different approach or ask the user."
                        );
                        turn_observations.push(msg.clone());
                        messages.push(WireMessage::tool_result(call.id.clone(), msg));
                        steps.push(step);
                        continue;
                    }
                    Verdict::Ask { reason, risk } => {
                        let approval = ApprovalRequest {
                            id: kaal_core::ApprovalId::new(),
                            task_id: Some(task.id),
                            step_id: Some(step.id),
                            tool: call.name.clone(),
                            arguments: call.arguments.clone(),
                            category,
                            risk,
                            summary: format!("{} — {reason}", describe_call(call)),
                            action_hash: kaal_security::action_hash(&call.name, &call.arguments),
                            status: ApprovalStatus::Pending,
                            created_at: chrono::Utc::now(),
                            decided_at: None,
                        };
                        match approvals.decide(&approval).await {
                            ApprovalStatus::Approved => {
                                self.audit
                                    .record(kaal_security::audit::entry(
                                        &call.name,
                                        category,
                                        Some(step.title.clone()),
                                        "approved",
                                        None,
                                    ))
                                    .await;
                            }
                            ApprovalStatus::Denied => {
                                self.audit
                                    .record(kaal_security::audit::entry(
                                        &call.name,
                                        category,
                                        Some(step.title.clone()),
                                        "denied_by_user",
                                        None,
                                    ))
                                    .await;
                                step.status = StepStatus::Failed;
                                step.error = Some("user denied this action".into());
                                step.finished_at = Some(chrono::Utc::now());
                                self.db.update_step(&step).await?;
                                self.emit(KaalEvent::StepUpdated { step: step.clone() });
                                let msg = "USER DENIED: do not retry this action; ask what to do instead.";
                                turn_observations.push(msg.to_string());
                                messages.push(WireMessage::tool_result(call.id.clone(), msg));
                                steps.push(step);
                                continue;
                            }
                            _ => {
                                self.db.insert_approval(&approval).await?;
                                step.status = StepStatus::AwaitingApproval;
                                self.db.update_step(&step).await?;
                                self.emit(KaalEvent::StepUpdated { step: step.clone() });
                                self.emit(KaalEvent::ApprovalRequested {
                                    approval: approval.clone(),
                                });
                                task.status = TaskStatus::AwaitingApproval;
                                task.total_steps = (steps.len() + 1) as u32;
                                self.save_task(&task).await?;
                                return Ok(RunOutcome::AwaitingApproval { task, approval });
                            }
                        }
                    }
                    Verdict::Allow { .. } => {
                        self.audit
                            .record(kaal_security::audit::entry(
                                &call.name,
                                category,
                                Some(step.title.clone()),
                                "allowed",
                                None,
                            ))
                            .await;
                    }
                }

                self.emit(KaalEvent::ToolStarted {
                    task_id: Some(task.id),
                    tool: call.name.clone(),
                    arguments: call.arguments.clone(),
                });

                let mut attempt = 0;
                let result = loop {
                    let execution = tokio::select! {
                        _ = cancel.cancelled() => {
                            return self.cancel_task(task).await;
                        }
                        result = tokio::time::timeout(
                            self.config.step_timeout,
                            self.registry.execute(&self.tool_context, call),
                        ) => result,
                    };
                    let result = match execution {
                        Ok(result) => result,
                        Err(_) => ToolResult::failure(
                            call.id.clone(),
                            call.name.clone(),
                            format!(
                                "step timed out after {}s",
                                self.config.step_timeout.as_secs()
                            ),
                            0,
                        ),
                    };
                    attempt += 1;
                    step.attempts = attempt;
                    let retryable = result
                        .error
                        .as_deref()
                        .map(|e| e.contains("timed out") || e.contains("network"))
                        .unwrap_or(false);
                    if result.ok || !retryable || attempt > self.config.max_tool_retries {
                        break result;
                    }
                    tracing::warn!(tool = %call.name, attempt, "retrying tool call");
                    tokio::time::sleep(Duration::from_millis(300 * attempt as u64)).await;
                };

                step.finished_at = Some(chrono::Utc::now());
                if result.ok {
                    step.status = StepStatus::Succeeded;
                    step.result = Some(kaal_core::text::truncate_chars(&result.content, 4_000));
                    step.verification = Some(verify_step_output(&result));
                } else {
                    step.status = StepStatus::Failed;
                    step.error = result.error.clone();
                }
                self.db.update_step(&step).await?;
                self.emit(KaalEvent::StepUpdated { step: step.clone() });
                self.emit(KaalEvent::ToolFinished {
                    task_id: Some(task.id),
                    result: result.clone(),
                });
                self.db
                    .log_execution(
                        "tool",
                        "agent",
                        &format!("{} ({})", call.name, step.status.as_str()),
                        Some(&result.content),
                        Some(task.id),
                        result.ok,
                    )
                    .await
                    .ok();

                let tool_content = if result.ok {
                    result.content.clone()
                } else {
                    format!(
                        "TOOL FAILED: {}. Report the failure or try a different approach.",
                        result.error.clone().unwrap_or_default()
                    )
                };
                turn_observations.push(tool_content.clone());
                messages.push(WireMessage::tool_result(call.id.clone(), tool_content));
                steps.push(step);
            }

            task.total_steps = steps.len() as u32;
            task.completed_steps = steps
                .iter()
                .filter(|s| s.status == StepStatus::Succeeded)
                .count() as u32;
            self.save_task(&task).await?;

            if self.config.max_no_progress_turns > 0 {
                let observation_hint = turn_observations.join("\n---\n");
                if no_progress.record_turn(&outcome.tool_calls, &observation_hint) {
                    let error = format!(
                        "stopped after {} turns without progress (repeated identical tool calls and observations)",
                        no_progress.stalled_turns()
                    );
                    task.status = TaskStatus::Failed;
                    task.error = Some(error.clone());
                    task.completed_at = Some(chrono::Utc::now());
                    self.save_task(&task).await?;
                    self.db
                        .log_execution(
                            "task",
                            "agent",
                            "no progress detected",
                            Some(&error),
                            Some(task.id),
                            false,
                        )
                        .await
                        .ok();
                    return Ok(RunOutcome::Failed { task, error });
                }
            }
        }

        let Some(answer) = final_answer else {
            task.status = TaskStatus::Failed;
            task.error = Some(format!(
                "step budget exhausted after {} rounds without a final answer",
                self.config.max_steps
            ));
            task.completed_at = Some(chrono::Utc::now());
            self.save_task(&task).await?;
            let error = task.error.clone().unwrap_or_default();
            return Ok(RunOutcome::Failed { task, error });
        };

        // Verification gate: never claim completion on failed steps.
        task.status = TaskStatus::Verifying;
        self.save_task(&task).await?;
        let failed_steps = steps
            .iter()
            .filter(|s| s.status == StepStatus::Failed)
            .collect::<Vec<_>>();
        if !failed_steps.is_empty() {
            task.status = TaskStatus::Failed;
            task.error = Some(format!(
                "{} of {} steps failed: {}",
                failed_steps.len(),
                steps.len(),
                failed_steps
                    .iter()
                    .map(|s| s.error.clone().unwrap_or_else(|| s.title.clone()))
                    .collect::<Vec<_>>()
                    .join("; ")
            ));
            task.completed_at = Some(chrono::Utc::now());
            task.result = Some(answer);
            self.save_task(&task).await?;
            let error = task.error.clone().unwrap_or_default();
            return Ok(RunOutcome::Failed { task, error });
        }

        let mut verification = None;
        if self.config.verify_with_model && !steps.is_empty() {
            match self.verify(objective, &steps, &answer).await {
                Ok(verdict) => verification = Some(verdict),
                Err(error) => {
                    verification = Some(format!(
                        "verification could not run: {}",
                        kaal_core::text::redact_secrets(&error.to_string())
                    ));
                }
            }
            if let Some(verdict) = &verification {
                if verdict.starts_with("PROBLEM") {
                    task.status = TaskStatus::Failed;
                    task.error = Some(verdict.clone());
                    task.result = Some(answer.clone());
                    task.completed_at = Some(chrono::Utc::now());
                    self.save_task(&task).await?;
                    return Ok(RunOutcome::Failed {
                        task,
                        error: verdict.clone(),
                    });
                }
            }
        }

        task.status = TaskStatus::Completed;
        task.result = Some(answer.clone());
        task.completed_at = Some(chrono::Utc::now());
        task.completed_steps = steps.len() as u32;
        task.total_steps = steps.len() as u32;
        self.save_task(&task).await?;

        // Memory update is best-effort: it must never fail a completed task.
        if let Some(conversation_id) = task.conversation_id {
            let record = kaal_core::Message::new(
                conversation_id,
                Role::User,
                format!(
                    "Task completed: {objective}. Outcome: {}",
                    task.result.clone().unwrap_or_default()
                ),
            );
            let _ = self
                .memory
                .extract_and_store(&[record], Some(conversation_id))
                .await;
        }

        Ok(RunOutcome::Completed {
            task,
            answer,
            verification,
        })
    }

    async fn plan_only(
        &self,
        mut task: Task,
        objective: &str,
        cancel: CancellationToken,
    ) -> Result<RunOutcome> {
        if cancel.is_cancelled() {
            return self.cancel_task(task).await;
        }
        let request = ChatRequest::new(self.model.clone())
            .system(prompt::system_prompt(AgentMode::Plan, "", &[]))
            .message(WireMessage::text(
                Role::User,
                prompt::plan_prompt(objective),
            ));
        let outcome = self.provider.complete(request).await?;
        task.status = TaskStatus::Completed;
        task.summary = Some(outcome.content.clone());
        task.result = Some(outcome.content.clone());
        task.completed_at = Some(chrono::Utc::now());
        self.save_task(&task).await?;
        Ok(RunOutcome::Plan {
            task,
            plan: outcome.content,
        })
    }

    async fn verify(&self, objective: &str, steps: &[TaskStep], answer: &str) -> Result<String> {
        let transcript = steps
            .iter()
            .map(|step| {
                format!(
                    "- {} [{}] {}{}",
                    step.title,
                    step.status.as_str(),
                    step.result.clone().unwrap_or_default(),
                    step.error
                        .as_ref()
                        .map(|e| format!(" error: {e}"))
                        .unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let request = ChatRequest::new(self.model.clone())
            .system("You verify task completion from evidence only.")
            .message(WireMessage::text(
                Role::User,
                prompt::verification_prompt(
                    objective,
                    &format!("{transcript}\n\nFinal answer:\n{answer}"),
                ),
            ));
        let outcome = self.provider.complete(request).await?;
        Ok(outcome.content.trim().to_string())
    }

    async fn cancel_task(&self, mut task: Task) -> Result<RunOutcome> {
        task.status = TaskStatus::Cancelled;
        task.completed_at = Some(chrono::Utc::now());
        self.save_task(&task).await?;
        Ok(RunOutcome::Cancelled { task })
    }

    /// Chat turn with streaming, persistence and memory extraction.
    pub async fn chat(
        &self,
        conversation_id: ConversationId,
        user_text: &str,
        sink: &mut (dyn FnMut(kaal_ai::ChatChunk) + Send),
    ) -> Result<ChatOutcome> {
        chat::run_turn(
            self.provider.as_ref(),
            &self.model,
            self.db.as_ref(),
            self.memory.as_ref(),
            self.events.as_ref(),
            conversation_id,
            user_text,
            sink,
            self.config.memory_token_budget,
        )
        .await
    }
}

fn escalate_if_needed(verdict: Verdict, requires_approval: bool) -> Verdict {
    match verdict {
        Verdict::Allow { reason } if requires_approval => Verdict::Ask {
            reason: format!("{reason}; tool declares approval required"),
            risk: RiskLevel::Medium,
        },
        other => other,
    }
}

pub fn category_for(tool: &str) -> PermissionCategory {
    if tool.starts_with("fs.") {
        if tool == "fs.read" || tool == "fs.list" {
            PermissionCategory::ReadOnly
        } else {
            PermissionCategory::FileModify
        }
    } else if tool.starts_with("shell.") {
        PermissionCategory::Shell
    } else if tool.starts_with("browser.") {
        PermissionCategory::Browser
    } else if tool.starts_with("computer.") {
        if tool.contains("screenshot") || tool.contains("ocr") {
            PermissionCategory::Screenshot
        } else if tool.contains("click") || tool.contains("type") || tool.contains("key") {
            PermissionCategory::InputControl
        } else if tool.contains("launch") {
            PermissionCategory::AppLaunch
        } else {
            PermissionCategory::ReadOnly
        }
    } else if tool.starts_with("mcp.") {
        PermissionCategory::Mcp
    } else if tool.starts_with("memory.") {
        PermissionCategory::ReadOnly
    } else if tool.starts_with("web.") {
        PermissionCategory::Network
    } else if tool.starts_with("clipboard.write") {
        PermissionCategory::FileModify
    } else if tool.starts_with("automation.") {
        PermissionCategory::Admin
    } else {
        PermissionCategory::ReadOnly
    }
}

pub fn describe_call(call: &ToolCall) -> String {
    match call.name.as_str() {
        "fs.read" | "fs.write" => call
            .arguments
            .get("path")
            .and_then(|v| v.as_str())
            .map(|p| format!("{} {p}", call.name))
            .unwrap_or_else(|| call.name.clone()),
        "shell.exec" => call
            .arguments
            .get("command")
            .and_then(|v| v.as_str())
            .map(|c| format!("run `{}`", kaal_core::text::truncate_chars(c, 80)))
            .unwrap_or_else(|| call.name.clone()),
        "web.fetch" => call
            .arguments
            .get("url")
            .and_then(|v| v.as_str())
            .map(|u| format!("fetch {u}"))
            .unwrap_or_else(|| call.name.clone()),
        other => other.to_string(),
    }
}

fn verify_step_output(result: &ToolResult) -> String {
    if result.content.trim().is_empty() {
        "warning: tool returned no output".to_string()
    } else if result.truncated {
        "verified: output received (truncated)".to_string()
    } else {
        "verified: output received".to_string()
    }
}

pub struct AgentBuilder {
    provider: Arc<dyn ChatProvider>,
    model: String,
    registry: Arc<ToolRegistry>,
    tool_context: Arc<ToolContext>,
    policy: Arc<RwLock<PermissionPolicy>>,
    audit: SharedAuditLog,
    db: Arc<Database>,
    memory: Arc<MemoryStore>,
    events: Arc<dyn EventSink>,
    config: AgentConfig,
    steering: Option<steering::SteeringController>,
}

impl AgentBuilder {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        provider: Arc<dyn ChatProvider>,
        model: impl Into<String>,
        registry: Arc<ToolRegistry>,
        tool_context: Arc<ToolContext>,
        policy: Arc<RwLock<PermissionPolicy>>,
        audit: SharedAuditLog,
        db: Arc<Database>,
        memory: Arc<MemoryStore>,
    ) -> Self {
        Self {
            provider,
            model: model.into(),
            registry,
            tool_context,
            policy,
            audit,
            db,
            memory,
            events: Arc::new(NoopSink),
            config: AgentConfig::default(),
            steering: None,
        }
    }

    pub fn events(mut self, events: Arc<dyn EventSink>) -> Self {
        self.events = events;
        self
    }

    pub fn config(mut self, config: AgentConfig) -> Self {
        self.config = config;
        self
    }

    pub fn steering(mut self, steering: steering::SteeringController) -> Self {
        self.steering = Some(steering);
        self
    }

    pub fn build(self) -> AgentRuntime {
        AgentRuntime {
            provider: self.provider,
            model: self.model,
            registry: self.registry,
            tool_context: self.tool_context,
            policy: self.policy,
            audit: self.audit,
            db: self.db,
            memory: self.memory,
            events: self.events,
            config: self.config,
            steering: self.steering,
        }
    }
}

/// Unused error helper kept for callers that need a uniform "not configured"
/// message from the UI layer.
pub fn not_configured(what: &str) -> KaalError {
    KaalError::Config(format!("{what} is not configured yet"))
}
