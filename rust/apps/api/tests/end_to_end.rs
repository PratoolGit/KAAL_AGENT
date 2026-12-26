//! End-to-end tests: real axum server, real SQLite, real HTTP provider client.
//! The provider is a local stub that speaks the OpenAI streaming protocol.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::{
    Json, Router,
    body::Body,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use kaal_api::{AppState, router};
use serde_json::{Value, json};

async fn stub_models() -> impl IntoResponse {
    Json(json!({"object":"list","data":[{"id":"stub-model","object":"model"}]}))
}

async fn stub_chat(Json(body): Json<Value>) -> Response {
    let stream = body.get("stream").and_then(Value::as_bool).unwrap_or(false);
    if !stream {
        return Json(json!({
            "id":"stub","object":"chat.completion","model":"stub-model",
            "choices":[{"index":0,"message":{"role":"assistant","content":"non-stream reply"},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":1,"completion_tokens":2,"total_tokens":3}
        }))
        .into_response();
    }
    let events = concat!(
        "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Hello \"},\"finish_reason\":null}]}\n\n",
        "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"from stub\"},\"finish_reason\":null}]}\n\n",
        "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2,\"total_tokens\":5}}\n\n",
        "data: [DONE]\n\n"
    );
    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "text/event-stream")
        .body(Body::from(events))
        .expect("stub response")
}

async fn stub_auth(State(expected): State<String>, headers: HeaderMap) -> impl IntoResponse {
    let ok = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .map(|value| value == format!("Bearer {expected}"))
        .unwrap_or(false);
    if ok {
        Json(json!({"object":"list","data":[]}))
    } else {
        Json(json!({"error":{"message":"bad key"}}))
    }
}

async fn stub_server() -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let app = Router::new()
        .route("/v1/models", get(stub_models))
        .route("/v1/chat/completions", post(stub_chat))
        .route("/v1/probe", get(stub_auth))
        .with_state("stub-key".to_string());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind stub");
    let addr = listener.local_addr().expect("addr");
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (addr, handle)
}

struct Harness {
    base: String,
    token: String,
    client: reqwest::Client,
    _dir: tempfile::TempDir,
}

async fn harness() -> Harness {
    let dir = tempfile::tempdir().expect("tempdir");
    let token = "test-token".to_string();
    let state = AppState::bootstrap(dir.path().to_path_buf(), token.clone())
        .await
        .expect("state");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, router(Arc::clone(&state))).await;
    });
    Harness {
        base: format!("http://{addr}"),
        token,
        client: reqwest::Client::new(),
        _dir: dir,
    }
}

impl Harness {
    async fn get(&self, path: &str) -> Value {
        self.client
            .get(format!("{}{}", self.base, path))
            .bearer_auth(&self.token)
            .send()
            .await
            .expect("request")
            .json()
            .await
            .expect("json")
    }

    async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        let response = self
            .client
            .post(format!("{}{}", self.base, path))
            .bearer_auth(&self.token)
            .json(&body)
            .send()
            .await
            .expect("request");
        let status = response.status();
        let value = response.json().await.unwrap_or(Value::Null);
        (status, value)
    }
}

#[tokio::test]
async fn rejects_missing_token() {
    let h = harness().await;
    let response = h
        .client
        .get(format!("{}/api/bootstrap", h.base))
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn health_is_public_and_bootstrap_is_not() {
    let h = harness().await;
    let health = h
        .client
        .get(format!("{}/api/health", h.base))
        .send()
        .await
        .expect("request");
    assert_eq!(health.status(), StatusCode::OK);
    let boot = h.get("/api/bootstrap").await;
    assert!(boot["snapshot"]["tools"].as_u64().unwrap_or(0) >= 20);
    assert!(boot["capabilities"]["platform"].is_string());
}

#[tokio::test]
async fn provider_crud_and_streaming_chat_persists_messages() {
    let (stub_addr, _handle) = stub_server().await;
    let h = harness().await;

    let (status, created) = h
        .post(
            "/api/providers",
            json!({
                "kind": "openai_compatible",
                "name": "Stub",
                "apiKey": "stub-key",
                "baseUrl": format!("http://{stub_addr}/v1")
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "provider create failed: {created}");
    let provider_id = created["provider"]["id"]
        .as_str()
        .expect("provider id")
        .to_string();

    let (status, discovered) = h
        .post(&format!("/api/providers/{provider_id}/discover"), json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(discovered["discovered"].as_u64(), Some(1));

    let (status, test) = h
        .post(&format!("/api/providers/{provider_id}/test"), json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(test["ok"], json!(true));

    let response = h
        .client
        .post(format!("{}/api/chat", h.base))
        .bearer_auth(&h.token)
        .json(&json!({"text": "hello stub", "model": "stub-model", "mode": "ask"}))
        .send()
        .await
        .expect("chat request");
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.expect("sse body");
    assert!(body.contains("\"type\":\"delta\""));
    assert!(body.contains("Hello "));
    assert!(body.contains("from stub"));
    assert!(body.contains("\"type\":\"done\""));
    let conversation_id = body
        .lines()
        .find_map(|line| line.strip_prefix("data: "))
        .and_then(|data| serde_json::from_str::<Value>(data).ok())
        .and_then(|value| {
            value
                .get("conversationId")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .expect("conversation id in meta event");

    let messages = h
        .get(&format!("/api/conversations/{conversation_id}/messages"))
        .await;
    let list = messages["messages"].as_array().expect("messages");
    assert_eq!(list.len(), 2);
    assert_eq!(list[0]["role"], json!("user"));
    assert_eq!(list[1]["role"], json!("assistant"));
    assert!(
        list[1]["content"]
            .as_str()
            .unwrap_or("")
            .contains("from stub")
    );

    // Execute-mode chat must also persist both messages in the conversation thread.
    let exec_response = h
        .client
        .post(format!("{}/api/chat", h.base))
        .bearer_auth(&h.token)
        .json(&json!({"text": "run execute mode", "mode": "execute"}))
        .send()
        .await
        .expect("execute chat");
    assert_eq!(exec_response.status(), StatusCode::OK);
    let exec_body = exec_response.text().await.expect("exec sse body");
    let exec_conv_id = exec_body
        .lines()
        .find_map(|line| line.strip_prefix("data: "))
        .and_then(|data| serde_json::from_str::<Value>(data).ok())
        .and_then(|value| {
            value
                .get("conversationId")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .expect("execute conversation id");
    let exec_msgs = h
        .get(&format!("/api/conversations/{exec_conv_id}/messages"))
        .await;
    assert_eq!(
        exec_msgs["messages"].as_array().map(Vec::len),
        Some(2),
        "execute-mode chat should persist user + assistant messages"
    );
}

#[tokio::test]
async fn memory_roundtrip_and_search() {
    let h = harness().await;
    let (status, created) = h
        .post(
            "/api/memory",
            json!({"content":"Deploys happen on Thursdays","kind":"semantic","importance":0.7}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let id = created["memory"]["id"].as_str().expect("id").to_string();

    let found = h.get("/api/memory?query=Thursdays").await;
    assert_eq!(found["memories"].as_array().map(Vec::len), Some(1));

    let response = h
        .client
        .patch(format!("{}/api/memory/{id}", h.base))
        .bearer_auth(&h.token)
        .json(&json!({"content":"Deploys happen on Fridays","importance":0.9,"tags":["ops","release"]}))
        .send()
        .await
        .expect("patch memory");
    assert_eq!(response.status(), StatusCode::OK);
    let updated = h.get("/api/memory?query=Fridays").await;
    assert_eq!(updated["memories"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        updated["memories"][0]["content"],
        json!("Deploys happen on Fridays")
    );
    assert_eq!(updated["memories"][0]["tags"], json!(["ops", "release"]));

    let blank = h
        .client
        .patch(format!("{}/api/memory/{id}", h.base))
        .bearer_auth(&h.token)
        .json(&json!({"content":"   "}))
        .send()
        .await
        .expect("patch blank memory");
    assert_eq!(blank.status(), StatusCode::BAD_REQUEST);

    let exported = h.get("/api/memory/export").await;
    assert!(exported["memories"].as_array().is_some());
}

#[tokio::test]
async fn automation_runs_tool_steps() {
    let h = harness().await;
    let (status, created) = h
        .post(
            "/api/automations",
            json!({
                "name":"Time check",
                "trigger":{"type":"manual"},
                "steps":[{
                    "id":"11111111-1111-1111-1111-111111111111",
                    "title":"Now",
                    "tool":"time.now",
                    "arguments":{},
                    "condition":null,
                    "retries":1,
                    "continueOnError":false
                }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let id = created["automation"]["id"]
        .as_str()
        .expect("id")
        .to_string();

    let paused = h
        .client
        .patch(format!("{}/api/automations/{id}", h.base))
        .bearer_auth(&h.token)
        .json(&json!({"enabled": false}))
        .send()
        .await
        .expect("pause automation");
    assert_eq!(paused.status(), StatusCode::OK);
    let paused_body: Value = paused.json().await.expect("pause json");
    assert_eq!(paused_body["automation"]["enabled"], json!(false));

    let resumed = h
        .client
        .patch(format!("{}/api/automations/{id}", h.base))
        .bearer_auth(&h.token)
        .json(&json!({"enabled": true}))
        .send()
        .await
        .expect("resume automation");
    assert_eq!(resumed.status(), StatusCode::OK);
    let resumed_body: Value = resumed.json().await.expect("resume json");
    assert_eq!(resumed_body["automation"]["enabled"], json!(true));

    let (status, run) = h
        .post(&format!("/api/automations/{id}/run"), json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{run}");
    assert_eq!(run["run"]["status"], json!("succeeded"));
    assert!(run["run"]["output"].as_str().unwrap_or("").contains("utc"));
    let runs = h.get(&format!("/api/automations/{id}/runs")).await;
    assert_eq!(runs["runs"].as_array().map(Vec::len), Some(1));
}
