//! Integration tests for the M2 safety kernel:
//! - Loopback Host/Origin validation (DNS rebinding & CSRF defense)
//! - Emergency stop (`POST /api/stop`) & live task cancellation
//! - Approval `action_hash` verification, double-decision prevention, single-shot execution & denial
//! - Crash recovery of orphaned unfinished tasks during `AppState::bootstrap`
//! - Tamper-evident SHA-256 hash-chain audit log verification across real API calls

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use axum::http::StatusCode;
use kaal_api::{AppState, router};
use kaal_core::{
    AgentMode, ApprovalId, ApprovalRequest, ApprovalStatus, PermissionCategory, Result, RiskLevel,
    StepStatus, Task, TaskStatus, TaskStep, ToolCall, ToolCategory, ToolSource, ToolSpec,
};
use kaal_security::audit::{AuditLog, FileAuditLog};
use kaal_tools::{Tool, ToolContext, ToolOutcome};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

struct CountingTool {
    name: &'static str,
    calls: Arc<AtomicUsize>,
}

#[async_trait]
impl Tool for CountingTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.name.into(),
            description: "counts invocations for approval tests".into(),
            input_schema: json!({"type": "object", "properties": {"msg": {"type": "string"}}}),
            category: ToolCategory::System,
            risk: RiskLevel::Medium,
            requires_approval: true,
            source: ToolSource::Builtin,
        }
    }

    async fn invoke(&self, _ctx: &ToolContext, call: &ToolCall) -> Result<ToolOutcome> {
        let count = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        let msg = call
            .arguments
            .get("msg")
            .and_then(Value::as_str)
            .unwrap_or("ok");
        Ok(ToolOutcome::text(format!("ran #{count}: {msg}")))
    }
}

struct Harness {
    state: Arc<AppState>,
    base: String,
    token: String,
    client: reqwest::Client,
    dir: tempfile::TempDir,
}

async fn harness() -> Harness {
    let dir = tempfile::tempdir().expect("tempdir");
    let token = "safety-test-token".to_string();
    let state = AppState::bootstrap(dir.path().to_path_buf(), token.clone())
        .await
        .expect("state");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    let app_state = Arc::clone(&state);
    tokio::spawn(async move {
        let _ = axum::serve(listener, router(app_state)).await;
    });
    Harness {
        state,
        base: format!("http://{addr}"),
        token,
        client: reqwest::Client::new(),
        dir,
    }
}

fn make_approval(
    task_id: Option<kaal_core::TaskId>,
    step_id: Option<kaal_core::StepId>,
    tool: &str,
    arguments: Value,
) -> ApprovalRequest {
    ApprovalRequest {
        id: ApprovalId::new(),
        task_id,
        step_id,
        tool: tool.into(),
        action_hash: kaal_security::action_hash(tool, &arguments),
        arguments,
        category: PermissionCategory::AppLaunch,
        risk: RiskLevel::Medium,
        summary: format!("run {tool}"),
        status: ApprovalStatus::Pending,
        created_at: chrono::Utc::now(),
        decided_at: None,
    }
}

#[tokio::test]
async fn rejects_bad_host_and_cross_site_origin_while_allowing_loopback() {
    let h = harness().await;

    // Cross-site Origin -> 403
    let cross_origin = h
        .client
        .get(format!("{}/api/bootstrap", h.base))
        .bearer_auth(&h.token)
        .header("Origin", "https://evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(cross_origin.status(), StatusCode::FORBIDDEN);

    // Null Origin -> 403
    let null_origin = h
        .client
        .get(format!("{}/api/bootstrap", h.base))
        .bearer_auth(&h.token)
        .header("Origin", "null")
        .send()
        .await
        .unwrap();
    assert_eq!(null_origin.status(), StatusCode::FORBIDDEN);

    // Userinfo bypass attempt -> 403
    let userinfo_origin = h
        .client
        .get(format!("{}/api/bootstrap", h.base))
        .bearer_auth(&h.token)
        .header("Origin", "http://localhost@evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(userinfo_origin.status(), StatusCode::FORBIDDEN);

    // DNS rebinding Host and bracketed IPv6 bypass attempts -> 403
    for host in [
        "attacker.example:12345",
        "[::1].evil.com",
        "[::1]@evil.com",
        "[::1]:80evil",
        "[::1]:",
        "::1.evil.com",
    ] {
        let resp = h
            .client
            .get(format!("{}/api/bootstrap", h.base))
            .bearer_auth(&h.token)
            .header("Host", host)
            .send()
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::FORBIDDEN,
            "expected 403 for Host {host}"
        );
    }

    // IPv6 Origin bypass -> 403
    let bad_ipv6_origin = h
        .client
        .get(format!("{}/api/bootstrap", h.base))
        .bearer_auth(&h.token)
        .header("Origin", "http://[::1].evil.com")
        .send()
        .await
        .unwrap();
    assert_eq!(bad_ipv6_origin.status(), StatusCode::FORBIDDEN);

    // Valid loopback request without Origin -> 200
    let loopback = h
        .client
        .get(format!("{}/api/bootstrap", h.base))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap();
    assert_eq!(loopback.status(), StatusCode::OK);

    // Valid bracketed and bare IPv6 Host headers -> 200
    for host in ["[::1]:12345", "[::1]", "::1"] {
        let resp = h
            .client
            .get(format!("{}/api/bootstrap", h.base))
            .bearer_auth(&h.token)
            .header("Host", host)
            .send()
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::OK,
            "expected 200 for Host {host}"
        );
    }

    // Valid localhost, IPv6, and Tauri Origins -> 200
    for origin in [
        "http://localhost:5173",
        "http://127.0.0.1:12345",
        "http://[::1]:12345",
        "tauri://localhost",
        "http://tauri.localhost",
        "https://tauri.localhost",
    ] {
        let resp = h
            .client
            .get(format!("{}/api/bootstrap", h.base))
            .bearer_auth(&h.token)
            .header("Origin", origin)
            .send()
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::OK,
            "expected 200 for origin {origin}"
        );
    }
}

#[tokio::test]
async fn emergency_stop_cancels_runs_and_records_verified_audit_entry() {
    let h = harness().await;

    let task = Task::new("long running task", AgentMode::Execute);
    let registered_token = CancellationToken::new();
    h.state.register_run(task.id, registered_token.clone());

    let child_token = h.state.child_run_token();
    assert!(!registered_token.is_cancelled());
    assert!(!child_token.is_cancelled());

    let resp = h
        .client
        .post(format!("{}/api/stop", h.base))
        .bearer_auth(&h.token)
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["stopped"], true);
    assert_eq!(body["cancelledRuns"], 1);
    assert!(registered_token.is_cancelled());
    assert!(child_token.is_cancelled());

    // Subsequent runs after emergency stop get a fresh uncancelled parent token.
    let after_stop = h.state.child_run_token();
    assert!(!after_stop.is_cancelled());

    let audit_log = FileAuditLog::new(&h.dir.path().join("audit")).unwrap();
    let recent = audit_log.recent(10).await.unwrap();
    assert!(recent.iter().any(|e| e.action == "system.emergency_stop"));
    assert!(audit_log.verify_chain().await.unwrap() >= 1);
}

#[tokio::test]
async fn cancel_task_cancels_live_run_token() {
    let h = harness().await;
    let mut task = Task::new("cancellable work", AgentMode::Execute);
    task.status = TaskStatus::Running;
    h.state.db.insert_task(&task).await.unwrap();

    let token = CancellationToken::new();
    h.state.register_run(task.id, token.clone());

    let resp = h
        .client
        .post(format!("{}/api/tasks/{}/cancel", h.base, task.id.as_uuid()))
        .bearer_auth(&h.token)
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["liveCancelled"], true);
    assert_eq!(body["task"]["status"], "cancelled");
    assert!(token.is_cancelled());

    let stored = h.state.db.get_task(task.id).await.unwrap().unwrap();
    assert_eq!(stored.status, TaskStatus::Cancelled);

    // Calling cancel again reports liveCancelled: false.
    let resp2 = h
        .client
        .post(format!("{}/api/tasks/{}/cancel", h.base, task.id.as_uuid()))
        .bearer_auth(&h.token)
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    let body2: Value = resp2.json().await.unwrap();
    assert_eq!(body2["liveCancelled"], false);
}

#[tokio::test]
async fn approvals_enforce_action_hash_single_shot_execution_and_denial() {
    let h = harness().await;
    let calls = Arc::new(AtomicUsize::new(0));
    h.state.tools.register(Arc::new(CountingTool {
        name: "test.count",
        calls: Arc::clone(&calls),
    }));

    // 1. Safe approval with linked task/step
    let mut task1 = Task::new("approved op", AgentMode::Execute);
    task1.status = TaskStatus::AwaitingApproval;
    h.state.db.insert_task(&task1).await.unwrap();
    let mut step1 = TaskStep::new(task1.id, 0, "count", "test.count");
    step1.status = StepStatus::AwaitingApproval;
    h.state.db.insert_step(&step1).await.unwrap();

    let approval1 = make_approval(
        Some(task1.id),
        Some(step1.id),
        "test.count",
        json!({"msg": "hello"}),
    );
    h.state.db.insert_approval(&approval1).await.unwrap();

    // Mismatched client actionHash -> 409, does NOT execute
    let mismatch = h
        .client
        .post(format!("{}/api/approvals/{}", h.base, approval1.id))
        .bearer_auth(&h.token)
        .json(&json!({"decision": "approve", "actionHash": "deadbeef"}))
        .send()
        .await
        .unwrap();
    assert_eq!(mismatch.status(), StatusCode::CONFLICT);
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    // Correct actionHash -> 200, executes exactly once
    let ok = h
        .client
        .post(format!("{}/api/approvals/{}", h.base, approval1.id))
        .bearer_auth(&h.token)
        .json(&json!({"decision": "approve", "actionHash": approval1.action_hash}))
        .send()
        .await
        .unwrap();
    assert_eq!(ok.status(), StatusCode::OK);
    let ok_body: Value = ok.json().await.unwrap();
    assert_eq!(ok_body["status"], "approved");
    assert_eq!(ok_body["executed"], true);
    assert_eq!(ok_body["ok"], true);
    assert!(
        ok_body["output"]
            .as_str()
            .unwrap()
            .contains("ran #1: hello")
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let done_task = h.state.db.get_task(task1.id).await.unwrap().unwrap();
    assert_eq!(done_task.status, TaskStatus::Completed);
    let done_steps = h.state.db.list_steps(task1.id).await.unwrap();
    assert_eq!(done_steps[0].status, StepStatus::Succeeded);

    // Double decision -> 409, does NOT execute again
    let replay = h
        .client
        .post(format!("{}/api/approvals/{}", h.base, approval1.id))
        .bearer_auth(&h.token)
        .json(&json!({"decision": "approve", "actionHash": approval1.action_hash}))
        .send()
        .await
        .unwrap();
    assert_eq!(replay.status(), StatusCode::CONFLICT);
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    // 2. Tampered stored action_hash -> 409 and denied without execution
    let mut tampered = make_approval(None, None, "test.count", json!({"msg": "evil"}));
    tampered.action_hash = "0".repeat(64);
    h.state.db.insert_approval(&tampered).await.unwrap();
    let tampered_resp = h
        .client
        .post(format!("{}/api/approvals/{}", h.base, tampered.id))
        .bearer_auth(&h.token)
        .json(&json!({"decision": "approve"}))
        .send()
        .await
        .unwrap();
    assert_eq!(tampered_resp.status(), StatusCode::CONFLICT);
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    // 3. Deny -> 200, executed: false, linked task/step cancelled
    let mut task2 = Task::new("denied op", AgentMode::Execute);
    task2.status = TaskStatus::AwaitingApproval;
    h.state.db.insert_task(&task2).await.unwrap();
    let mut step2 = TaskStep::new(task2.id, 0, "count", "test.count");
    step2.status = StepStatus::AwaitingApproval;
    h.state.db.insert_step(&step2).await.unwrap();

    let approval2 = make_approval(
        Some(task2.id),
        Some(step2.id),
        "test.count",
        json!({"msg": "nope"}),
    );
    h.state.db.insert_approval(&approval2).await.unwrap();

    let denied = h
        .client
        .post(format!("{}/api/approvals/{}", h.base, approval2.id))
        .bearer_auth(&h.token)
        .json(&json!({"decision": "deny"}))
        .send()
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::OK);
    let denied_body: Value = denied.json().await.unwrap();
    assert_eq!(denied_body["status"], "denied");
    assert_eq!(denied_body["executed"], false);
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let cancelled_task = h.state.db.get_task(task2.id).await.unwrap().unwrap();
    assert_eq!(cancelled_task.status, TaskStatus::Cancelled);
    assert_eq!(cancelled_task.error.as_deref(), Some("user denied action"));
    let cancelled_steps = h.state.db.list_steps(task2.id).await.unwrap();
    assert_eq!(cancelled_steps[0].status, StepStatus::Cancelled);

    // Audit chain across all approval events verifies cleanly and detects tampering.
    let audit_log = FileAuditLog::new(&h.dir.path().join("audit")).unwrap();
    let count = audit_log.verify_chain().await.unwrap();
    assert!(count >= 5, "expected at least 5 audit entries, got {count}");

    let raw = std::fs::read_to_string(audit_log.path()).unwrap();
    let corrupted = raw.replacen("approved", "forged", 1);
    assert_ne!(raw, corrupted);
    std::fs::write(audit_log.path(), corrupted).unwrap();
    assert!(audit_log.verify_chain().await.is_err());
}

#[tokio::test]
async fn bootstrap_recovers_orphaned_tasks_without_touching_awaiting_approval() {
    let dir = tempfile::tempdir().expect("tempdir");

    let mut running = Task::new("was running", AgentMode::Execute);
    running.status = TaskStatus::Running;
    let mut planning = Task::new("was planning", AgentMode::Execute);
    planning.status = TaskStatus::Planning;
    let mut awaiting = Task::new("needs click", AgentMode::Execute);
    awaiting.status = TaskStatus::AwaitingApproval;

    {
        let state1 = AppState::bootstrap(dir.path().to_path_buf(), "tok".into())
            .await
            .unwrap();
        state1.db.insert_task(&running).await.unwrap();
        state1.db.insert_task(&planning).await.unwrap();
        state1.db.insert_task(&awaiting).await.unwrap();
        state1.shutdown().await;
    }

    // Re-bootstrap simulates restart after crash while tasks were unfinished.
    let state2 = AppState::bootstrap(dir.path().to_path_buf(), "tok".into())
        .await
        .unwrap();

    let rec_running = state2.db.get_task(running.id).await.unwrap().unwrap();
    assert_eq!(rec_running.status, TaskStatus::Failed);
    assert!(
        rec_running
            .error
            .as_deref()
            .unwrap()
            .contains("interrupted by previous shutdown or crash")
    );
    assert!(rec_running.completed_at.is_some());

    let rec_planning = state2.db.get_task(planning.id).await.unwrap().unwrap();
    assert_eq!(rec_planning.status, TaskStatus::Failed);

    let kept_awaiting = state2.db.get_task(awaiting.id).await.unwrap().unwrap();
    assert_eq!(kept_awaiting.status, TaskStatus::AwaitingApproval);
    assert!(kept_awaiting.completed_at.is_none());

    let audit_log = FileAuditLog::new(&dir.path().join("audit")).unwrap();
    assert_eq!(audit_log.verify_chain().await.unwrap(), 2);
}

struct FailingTool;

#[async_trait]
impl Tool for FailingTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "test.fail".into(),
            description: "always fails".into(),
            input_schema: json!({"type": "object"}),
            category: ToolCategory::System,
            risk: RiskLevel::Medium,
            requires_approval: true,
            source: ToolSource::Builtin,
        }
    }

    async fn invoke(&self, _ctx: &ToolContext, _call: &ToolCall) -> Result<ToolOutcome> {
        Err(kaal_core::KaalError::Tool("boom".into()))
    }
}

#[tokio::test]
async fn explicit_deny_policy_cannot_be_bypassed_via_approval() {
    let h = harness().await;
    let calls = Arc::new(AtomicUsize::new(0));
    h.state.tools.register(Arc::new(CountingTool {
        name: "test.denied",
        calls: Arc::clone(&calls),
    }));

    // Add explicit Deny rule for test.denied.
    {
        let mut policy = h.state.policy.write();
        let mut rules = policy.rules().to_vec();
        rules.push(kaal_core::PermissionRule::new(
            PermissionCategory::AppLaunch,
            "test.denied",
            kaal_core::PermissionDecision::Deny,
        ));
        *policy = kaal_security::PermissionPolicy::new(rules, 1);
    }

    let mut task = Task::new("denied by policy", AgentMode::Execute);
    task.status = TaskStatus::AwaitingApproval;
    h.state.db.insert_task(&task).await.unwrap();
    let mut step = TaskStep::new(task.id, 0, "denied op", "test.denied");
    step.status = StepStatus::AwaitingApproval;
    h.state.db.insert_step(&step).await.unwrap();

    let approval = make_approval(Some(task.id), Some(step.id), "test.denied", json!({}));
    h.state.db.insert_approval(&approval).await.unwrap();

    let resp = h
        .client
        .post(format!("{}/api/approvals/{}", h.base, approval.id))
        .bearer_auth(&h.token)
        .json(&json!({"decision": "approve", "actionHash": approval.action_hash}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    let updated_task = h.state.db.get_task(task.id).await.unwrap().unwrap();
    assert_eq!(updated_task.status, TaskStatus::Failed);
    let updated_steps = h.state.db.list_steps(task.id).await.unwrap();
    assert_eq!(updated_steps[0].status, StepStatus::Failed);
    assert!(h.state.db.pending_approvals().await.unwrap().is_empty());

    let audit_log = FileAuditLog::new(&h.dir.path().join("audit")).unwrap();
    let recent = audit_log.recent(10).await.unwrap();
    assert!(recent.iter().any(|e| e.action == "approval.policy_denied"));
    assert!(audit_log.verify_chain().await.unwrap() >= 1);
}

#[tokio::test]
async fn destructive_shell_command_is_blocked_on_approval() {
    let h = harness().await;

    let mut task = Task::new("wipe disk", AgentMode::Execute);
    task.status = TaskStatus::AwaitingApproval;
    h.state.db.insert_task(&task).await.unwrap();
    let mut step = TaskStep::new(task.id, 0, "rm", "shell.exec");
    step.status = StepStatus::AwaitingApproval;
    h.state.db.insert_step(&step).await.unwrap();

    let args = json!({"command": "rm -rf /tmp/nonexistent-kaal-test-dir"});
    let approval = ApprovalRequest {
        id: ApprovalId::new(),
        task_id: Some(task.id),
        step_id: Some(step.id),
        tool: "shell.exec".into(),
        action_hash: kaal_security::action_hash("shell.exec", &args),
        arguments: args,
        category: PermissionCategory::Shell,
        risk: RiskLevel::Critical,
        summary: "run rm -rf".into(),
        status: ApprovalStatus::Pending,
        created_at: chrono::Utc::now(),
        decided_at: None,
    };
    h.state.db.insert_approval(&approval).await.unwrap();

    let resp = h
        .client
        .post(format!("{}/api/approvals/{}", h.base, approval.id))
        .bearer_auth(&h.token)
        .json(&json!({"decision": "approve", "actionHash": approval.action_hash}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    let updated_task = h.state.db.get_task(task.id).await.unwrap().unwrap();
    assert_eq!(updated_task.status, TaskStatus::Failed);
    let updated_steps = h.state.db.list_steps(task.id).await.unwrap();
    assert_eq!(updated_steps[0].status, StepStatus::Failed);
    assert!(h.state.db.pending_approvals().await.unwrap().is_empty());
}

#[tokio::test]
async fn failed_tool_execution_marks_step_and_task_failed() {
    let h = harness().await;
    h.state.tools.register(Arc::new(FailingTool));

    let mut task = Task::new("failing op", AgentMode::Execute);
    task.status = TaskStatus::AwaitingApproval;
    h.state.db.insert_task(&task).await.unwrap();
    let mut step = TaskStep::new(task.id, 0, "fail", "test.fail");
    step.status = StepStatus::AwaitingApproval;
    h.state.db.insert_step(&step).await.unwrap();

    let approval = make_approval(Some(task.id), Some(step.id), "test.fail", json!({}));
    h.state.db.insert_approval(&approval).await.unwrap();

    let resp = h
        .client
        .post(format!("{}/api/approvals/{}", h.base, approval.id))
        .bearer_auth(&h.token)
        .json(&json!({"decision": "approve", "actionHash": approval.action_hash}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["status"], "approved");
    assert_eq!(body["executed"], true);
    assert_eq!(body["ok"], false);
    assert!(body["error"].as_str().unwrap().contains("boom"));

    let updated_task = h.state.db.get_task(task.id).await.unwrap().unwrap();
    assert_eq!(updated_task.status, TaskStatus::Failed);
    let updated_steps = h.state.db.list_steps(task.id).await.unwrap();
    assert_eq!(updated_steps[0].status, StepStatus::Failed);
}

#[tokio::test]
async fn approval_refuses_execution_for_already_terminal_task() {
    let h = harness().await;
    let calls = Arc::new(AtomicUsize::new(0));
    h.state.tools.register(Arc::new(CountingTool {
        name: "test.after_cancel",
        calls: Arc::clone(&calls),
    }));

    let mut task = Task::new("cancelled before click", AgentMode::Execute);
    task.status = TaskStatus::Cancelled;
    task.completed_at = Some(chrono::Utc::now());
    h.state.db.insert_task(&task).await.unwrap();

    let approval = make_approval(Some(task.id), None, "test.after_cancel", json!({}));
    h.state.db.insert_approval(&approval).await.unwrap();

    let resp = h
        .client
        .post(format!("{}/api/approvals/{}", h.base, approval.id))
        .bearer_auth(&h.token)
        .json(&json!({"decision": "approve", "actionHash": approval.action_hash}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(h.state.db.pending_approvals().await.unwrap().is_empty());
}
