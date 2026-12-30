//! Integration tests for Wave 6 API routes:
//! - Deterministic zero-LLM System 1 routing (`POST /api/system1/route`)
//! - Live agent steering, pause, resume, takeover, and status endpoints
//! - Controlled browser status, URL validation, and policy enforcement

use std::sync::Arc;

use axum::http::StatusCode;
use kaal_api::{AppState, router};
use kaal_security::audit::{AuditLog, FileAuditLog};
use serde_json::{Value, json};

struct Harness {
    state: Arc<AppState>,
    base: String,
    token: String,
    client: reqwest::Client,
    dir: tempfile::TempDir,
}

async fn harness() -> Harness {
    let dir = tempfile::tempdir().expect("tempdir");
    let token = "nova-test-token".to_string();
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

#[tokio::test]
async fn system1_route_fast_and_escalate() {
    let h = harness().await;

    let open_calc = h
        .client
        .post(format!("{}/api/system1/route", h.base))
        .bearer_auth(&h.token)
        .json(&json!({ "input": "open calculator" }))
        .send()
        .await
        .unwrap();
    assert_eq!(open_calc.status(), StatusCode::OK);
    let body: Value = open_calc.json().await.unwrap();
    assert_eq!(body["decision"], "fast");
    assert_eq!(body["intent"]["kind"], "open_app");
    assert_eq!(body["intent"]["target"], "calculator");
    assert!(body["confidence"].as_f64().unwrap() >= 0.9);
    assert!(!body["reason"].as_str().unwrap().is_empty());

    let stop = h
        .client
        .post(format!("{}/api/system1/route", h.base))
        .bearer_auth(&h.token)
        .json(&json!({ "input": "stop" }))
        .send()
        .await
        .unwrap();
    assert_eq!(stop.status(), StatusCode::OK);
    let body: Value = stop.json().await.unwrap();
    assert_eq!(body["decision"], "fast");
    assert_eq!(body["intent"]["kind"], "stop");

    let escalate = h
        .client
        .post(format!("{}/api/system1/route", h.base))
        .bearer_auth(&h.token)
        .json(&json!({ "input": "delete old logs and then send report" }))
        .send()
        .await
        .unwrap();
    assert_eq!(escalate.status(), StatusCode::OK);
    let body: Value = escalate.json().await.unwrap();
    assert_eq!(body["decision"], "escalate");
    assert!(body["intent"].is_null());
    assert!(body["confidence"].is_null());
    assert!(!body["reason"].as_str().unwrap().is_empty());
}

#[tokio::test]
async fn agent_steering_pause_takeover_resume_lifecycle() {
    let h = harness().await;

    // Pause -> status reflects paused: true, takeover: false
    let pause = h
        .client
        .post(format!("{}/api/agent/pause", h.base))
        .bearer_auth(&h.token)
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(pause.status(), StatusCode::OK);
    let body: Value = pause.json().await.unwrap();
    assert_eq!(body["paused"], true);
    assert_eq!(body["takeover"], false);

    let status = h
        .client
        .get(format!("{}/api/agent/status", h.base))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap();
    assert_eq!(status.status(), StatusCode::OK);
    let body: Value = status.json().await.unwrap();
    assert_eq!(body["paused"], true);
    assert_eq!(body["takeover"], false);
    assert_eq!(body["activeRuns"], 0);

    // Steer queues a live note
    let steer = h
        .client
        .post(format!("{}/api/agent/steer", h.base))
        .bearer_auth(&h.token)
        .json(&json!({ "note": "focus on the summary tab" }))
        .send()
        .await
        .unwrap();
    assert_eq!(steer.status(), StatusCode::OK);
    let body: Value = steer.json().await.unwrap();
    assert_eq!(body["queued"], true);
    assert_eq!(
        h.state.steering.drain_steering(),
        vec!["focus on the summary tab"]
    );

    // Takeover pauses and raises takeover flag
    let takeover = h
        .client
        .post(format!("{}/api/agent/takeover", h.base))
        .bearer_auth(&h.token)
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(takeover.status(), StatusCode::OK);
    let body: Value = takeover.json().await.unwrap();
    assert_eq!(body["paused"], true);
    assert_eq!(body["takeover"], true);
    assert!(h.state.steering.is_paused());
    assert!(h.state.steering.takeover_requested());

    // Resume clears takeover and unpauses
    let resume = h
        .client
        .post(format!("{}/api/agent/resume", h.base))
        .bearer_auth(&h.token)
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(resume.status(), StatusCode::OK);
    let body: Value = resume.json().await.unwrap();
    assert_eq!(body["paused"], false);
    assert_eq!(body["takeover"], false);
    assert!(!h.state.steering.is_paused());
    assert!(!h.state.steering.takeover_requested());

    // Verify all lifecycle actions were recorded in the audit chain
    let audit_log = FileAuditLog::new(&h.dir.path().join("audit")).unwrap();
    let recent = audit_log.recent(20).await.unwrap();
    for action in [
        "agent.pause",
        "agent.steer",
        "agent.takeover",
        "agent.resume",
    ] {
        assert!(
            recent.iter().any(|e| e.action == action),
            "missing audit action {action}"
        );
    }
    assert!(audit_log.verify_chain().await.unwrap() >= 4);
}

#[tokio::test]
async fn agent_steer_rejects_blank_note() {
    let h = harness().await;

    for note in ["", "   ", "\t\n"] {
        let resp = h
            .client
            .post(format!("{}/api/agent/steer", h.base))
            .bearer_auth(&h.token)
            .json(&json!({ "note": note }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn browser_status_and_open_guards() {
    let h = harness().await;

    let status = h
        .client
        .get(format!("{}/api/browser/status", h.base))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap();
    assert_eq!(status.status(), StatusCode::OK);
    let body: Value = status.json().await.unwrap();
    assert_eq!(body["chromeFound"], kaal_browser::find_chrome().is_some());
    assert_eq!(body["active"], false);
    assert!(body["debugPort"].is_null());

    // Dangerous scheme rejected with 400
    let bad_url = h
        .client
        .post(format!("{}/api/browser/open", h.base))
        .bearer_auth(&h.token)
        .json(&json!({ "url": "javascript:alert(1)" }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_url.status(), StatusCode::BAD_REQUEST);

    // Valid URL blocked under default Ask policy with 403
    let unapproved = h
        .client
        .post(format!("{}/api/browser/open", h.base))
        .bearer_auth(&h.token)
        .json(&json!({ "url": "https://example.com" }))
        .send()
        .await
        .unwrap();
    assert_eq!(unapproved.status(), StatusCode::FORBIDDEN);
}
