//! Integration lifecycle tests: a real axum server, real SQLite, real vault,
//! and a local stub that speaks the provider's documented REST shape.
//!
//! Nothing here mocks the connector layer: every assertion runs the same code
//! path the desktop app uses.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use kaal_api::{AppState, router};
use serde_json::{Value, json};

#[derive(Clone)]
struct Stub {
    /// The bearer token the stub accepts.
    token: Arc<parking_lot::Mutex<String>>,
}

async fn stub_user(State(stub): State<Stub>, headers: HeaderMap) -> Response {
    let expected = stub.token.lock().clone();
    let provided = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_string();
    if provided != format!("Bearer {expected}") {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"message": "Bad credentials"})),
        )
            .into_response();
    }
    Json(json!({"login": "PratoolGit", "id": 1})).into_response()
}

async fn stub_server() -> (SocketAddr, Stub) {
    let stub = Stub {
        token: Arc::new(parking_lot::Mutex::new("ghp_valid".to_string())),
    };
    let app = Router::new()
        .route("/user", get(stub_user))
        .with_state(stub.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind stub");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (addr, stub)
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

    async fn send(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let request = match method {
            "POST" => self.client.post(format!("{}{}", self.base, path)),
            "PATCH" => self.client.patch(format!("{}{}", self.base, path)),
            "DELETE" => self.client.delete(format!("{}{}", self.base, path)),
            other => panic!("unsupported method {other}"),
        };
        let response = request
            .bearer_auth(&self.token)
            .json(&body)
            .send()
            .await
            .expect("request");
        let status = response.status();
        let value = response.json().await.unwrap_or(Value::Null);
        (status, value)
    }

    async fn tool_names(&self) -> Vec<String> {
        self.get("/api/tools")
            .await
            .get("tools")
            .and_then(Value::as_array)
            .map(|tools| {
                tools
                    .iter()
                    .filter_map(|tool| tool["name"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    async fn integrations(&self) -> Vec<Value> {
        self.get("/api/integrations")
            .await
            .get("configured")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    }
}

fn github_body(base: &str, secret: &str) -> Value {
    json!({
        "kind": "github",
        "name": "GitHub",
        "settings": { "base_url": format!("http://{base}") },
        "secret": secret,
    })
}

#[tokio::test]
async fn a_verified_connection_registers_agent_tools() {
    let (addr, _stub) = stub_server().await;
    let h = harness().await;
    let (status, body) = h
        .send(
            "POST",
            "/api/integrations",
            github_body(&addr.to_string(), "ghp_valid"),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["connected"], true);
    assert_eq!(body["integration"]["status"], "connected");
    assert_eq!(body["integration"]["hasCredential"], true);
    assert!(body["detail"].as_str().unwrap().contains("PratoolGit"));
    // The secret is never echoed back.
    assert!(!body.to_string().contains("ghp_valid"));

    let tools = h.tool_names().await;
    assert!(tools.contains(&"integration.github.list_issues".to_string()));
    assert!(tools.contains(&"integration.github.create_issue".to_string()));
}

#[tokio::test]
async fn a_failed_verification_is_recorded_not_hidden() {
    let (addr, _stub) = stub_server().await;
    let h = harness().await;
    let (status, body) = h
        .send(
            "POST",
            "/api/integrations",
            github_body(&addr.to_string(), "ghp_wrong"),
        )
        .await;
    // The configuration is still saved so the user can fix it.
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["connected"], false);
    assert_eq!(body["integration"]["status"], "error");
    assert!(body["error"].as_str().unwrap().contains("401"));
    assert!(
        !h.tool_names()
            .await
            .contains(&"integration.github.list_issues".to_string())
    );
}

#[tokio::test]
async fn updating_without_a_secret_keeps_the_stored_credential() {
    let (addr, _stub) = stub_server().await;
    let h = harness().await;
    let (_, created) = h
        .send(
            "POST",
            "/api/integrations",
            github_body(&addr.to_string(), "ghp_valid"),
        )
        .await;
    let id = created["integration"]["id"].as_str().unwrap().to_string();

    let (status, updated) = h
        .send(
            "PATCH",
            &format!("/api/integrations/{id}"),
            json!({"name": "Work GitHub", "settings": {"base_url": format!("http://{addr}")}}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["integration"]["id"], id.as_str());
    assert_eq!(updated["integration"]["name"], "Work GitHub");
    assert_eq!(updated["connected"], true, "the old token must still work");

    let all = h.integrations().await;
    assert_eq!(all.len(), 1, "an update must not create a second row");
}

#[tokio::test]
async fn rotating_a_secret_to_an_invalid_one_disables_the_tools() {
    let (addr, stub) = stub_server().await;
    let h = harness().await;
    let (_, created) = h
        .send(
            "POST",
            "/api/integrations",
            github_body(&addr.to_string(), "ghp_valid"),
        )
        .await;
    let id = created["integration"]["id"].as_str().unwrap().to_string();

    *stub.token.lock() = "ghp_rotated".into();
    let (status, updated) = h
        .send(
            "PATCH",
            &format!("/api/integrations/{id}"),
            json!({"secret": "ghp_valid"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["connected"], false);
    assert_eq!(updated["integration"]["status"], "error");
    assert!(
        !h.tool_names()
            .await
            .contains(&"integration.github.list_issues".to_string()),
        "a failed verification must remove the agent tools"
    );

    let (status, recovered) = h
        .send(
            "PATCH",
            &format!("/api/integrations/{id}"),
            json!({"secret": "ghp_rotated"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(recovered["connected"], true);
    assert!(
        h.tool_names()
            .await
            .contains(&"integration.github.list_issues".to_string())
    );
}

#[tokio::test]
async fn test_endpoint_updates_the_persisted_status() {
    let (addr, stub) = stub_server().await;
    let h = harness().await;
    let (_, created) = h
        .send(
            "POST",
            "/api/integrations",
            github_body(&addr.to_string(), "ghp_valid"),
        )
        .await;
    let id = created["integration"]["id"].as_str().unwrap().to_string();

    *stub.token.lock() = "ghp_other".into();
    let (status, body) = h
        .send("POST", &format!("/api/integrations/{id}/test"), json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["ok"], false);
    assert!(body["error"].as_str().unwrap().contains("401"));

    let listed = h.integrations().await;
    assert_eq!(listed[0]["status"], "error");
    assert!(listed[0]["lastError"].as_str().is_some());
    assert!(listed[0]["lastCheckedAt"].as_str().is_some());
}

#[tokio::test]
async fn disconnect_revokes_the_secret_but_keeps_the_configuration() {
    let (addr, _stub) = stub_server().await;
    let h = harness().await;
    let (_, created) = h
        .send(
            "POST",
            "/api/integrations",
            github_body(&addr.to_string(), "ghp_valid"),
        )
        .await;
    let id = created["integration"]["id"].as_str().unwrap().to_string();

    let (status, body) = h
        .send(
            "POST",
            &format!("/api/integrations/{id}/disconnect"),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["integration"]["status"], "disconnected");
    assert!(
        !h.tool_names()
            .await
            .contains(&"integration.github.list_issues".to_string())
    );

    let (status, retest) = h
        .send("POST", &format!("/api/integrations/{id}/test"), json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(retest["ok"], false);
    assert!(
        retest["error"]
            .as_str()
            .unwrap()
            .contains("no saved credential"),
        "the vault entry must be gone: {retest}"
    );

    let listed = h.integrations().await;
    assert_eq!(listed.len(), 1, "disconnect keeps the configuration");
}

#[tokio::test]
async fn deleting_removes_the_row_the_secret_and_the_tools() {
    let (addr, _stub) = stub_server().await;
    let h = harness().await;
    let (_, created) = h
        .send(
            "POST",
            "/api/integrations",
            github_body(&addr.to_string(), "ghp_valid"),
        )
        .await;
    let id = created["integration"]["id"].as_str().unwrap().to_string();

    let (status, _) = h
        .send("DELETE", &format!("/api/integrations/{id}"), Value::Null)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(h.integrations().await.is_empty());
    assert!(
        !h.tool_names()
            .await
            .contains(&"integration.github.list_issues".to_string())
    );
    let (status, _) = h
        .send("POST", &format!("/api/integrations/{id}/test"), json!({}))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_second_live_connection_of_the_same_kind_is_refused() {
    let (addr, _stub) = stub_server().await;
    let h = harness().await;
    let (status, _) = h
        .send(
            "POST",
            "/api/integrations",
            github_body(&addr.to_string(), "ghp_valid"),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = h
        .send(
            "POST",
            "/api/integrations",
            json!({
                "kind": "github",
                "name": "Second GitHub",
                "settings": {"base_url": format!("http://{addr}")},
                "secret": "ghp_valid",
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("already connected")
    );
}

#[tokio::test]
async fn invalid_settings_are_rejected_before_anything_is_saved() {
    let h = harness().await;
    let (status, body) = h
        .send(
            "POST",
            "/api/integrations",
            json!({"kind": "rest_api", "settings": {"base_url": "http://example.com"}}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body["error"]["message"].as_str().unwrap().contains("https"));
    assert!(h.integrations().await.is_empty());
}

#[tokio::test]
async fn sheets_requires_a_spreadsheet_id() {
    let h = harness().await;
    let (status, body) = h
        .send(
            "POST",
            "/api/integrations",
            json!({
                "kind": "google_sheets",
                "settings": {"client_id": "id", "client_secret": "secret"},
                "secret": "refresh",
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("spreadsheet_id")
    );
}

#[tokio::test]
async fn the_catalog_reports_the_actions_each_connector_exposes() {
    let h = harness().await;
    let catalog = h.get("/api/integrations").await;
    let entries = catalog["catalog"].as_array().unwrap();
    assert!(entries.len() >= 11);
    let github = entries
        .iter()
        .find(|entry| entry["kind"] == "github")
        .unwrap();
    assert!(github["auth"].as_str().unwrap().contains("token"));
}

#[tokio::test]
async fn oauth_start_returns_a_provider_url_and_rejects_remote_redirects() {
    let h = harness().await;
    let (status, body) = h
        .send(
            "POST",
            "/api/integrations/oauth/start",
            json!({
                "kind": "onedrive",
                "clientId": "cid",
                "clientSecret": "csecret",
                "redirectUri": "http://127.0.0.1:41821/api/integrations/oauth/callback",
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body["url"]
            .as_str()
            .unwrap()
            .starts_with("https://login.microsoftonline.com/")
    );
    assert!(!body.to_string().contains("csecret"));

    let (status, _) = h
        .send(
            "POST",
            "/api/integrations/oauth/start",
            json!({
                "kind": "onedrive",
                "clientId": "cid",
                "clientSecret": "csecret",
                "redirectUri": "https://evil.example.com/cb",
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn google_sign_in_never_uses_the_embedded_oauth_window() {
    let h = harness().await;
    let (status, body) = h
        .send(
            "POST",
            "/api/integrations/oauth/start",
            json!({
                "kind": "gmail",
                "clientId": "cid",
                "clientSecret": "csecret",
                "redirectUri": "http://127.0.0.1:41821/api/integrations/oauth/callback",
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("native Google sign-in")
    );
}

#[tokio::test]
async fn the_oauth_callback_is_public_but_rejects_unknown_states() {
    let h = harness().await;
    let response = h
        .client
        .get(format!(
            "{}/api/integrations/oauth/callback?code=abc&state=not-a-real-state",
            h.base
        ))
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.expect("body");
    assert!(body.contains("Connection failed"));
    assert!(body.contains("expired"));
    assert!(h.integrations().await.is_empty());
}

#[tokio::test]
async fn integrations_survive_a_restart() {
    let (addr, _stub) = stub_server().await;
    let dir = tempfile::tempdir().expect("tempdir");
    let token = "test-token".to_string();

    let start = |dir: std::path::PathBuf, token: String| async move {
        let state = AppState::bootstrap(dir, token).await.expect("state");
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            let _ = axum::serve(listener, router(Arc::clone(&state))).await;
        });
        format!("http://{addr}")
    };

    let base = start(dir.path().to_path_buf(), token.clone()).await;
    let client = reqwest::Client::new();
    let created: Value = client
        .post(format!("{base}/api/integrations"))
        .bearer_auth(&token)
        .json(&github_body(&addr.to_string(), "ghp_valid"))
        .send()
        .await
        .expect("request")
        .json()
        .await
        .expect("json");
    assert_eq!(created["connected"], true);

    // A fresh process over the same data directory.
    let base = start(dir.path().to_path_buf(), token.clone()).await;
    let client = reqwest::Client::new();
    let listed: Value = client
        .get(format!("{base}/api/integrations"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("request")
        .json()
        .await
        .expect("json");
    assert_eq!(listed["configured"].as_array().unwrap().len(), 1);
    assert_eq!(listed["configured"][0]["status"], "connected");

    let tools: Value = client
        .get(format!("{base}/api/tools"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("request")
        .json()
        .await
        .expect("json");
    let names: Vec<&str> = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert!(
        names.contains(&"integration.github.list_issues"),
        "tools must be restored after a restart: {names:?}"
    );
}
