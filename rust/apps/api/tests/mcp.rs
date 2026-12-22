//! MCP lifecycle through the HTTP API: a real stdio server subprocess, real
//! tool registration, and the guarantee that stopping a server removes its
//! tools from the agent registry.

use std::sync::Arc;

use kaal_api::{AppState, router};
use serde_json::{Value, json};

struct Harness {
    base: String,
    token: String,
    client: reqwest::Client,
    _dir: tempfile::TempDir,
}

async fn harness() -> Harness {
    let dir = tempfile::tempdir().expect("tempdir");
    let token = "mcp-token".to_string();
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

    async fn post(&self, path: &str, body: Value) -> Value {
        self.client
            .post(format!("{}{}", self.base, path))
            .bearer_auth(&self.token)
            .json(&body)
            .send()
            .await
            .expect("request")
            .json()
            .await
            .expect("json")
    }

    async fn delete(&self, path: &str) {
        self.client
            .delete(format!("{}{}", self.base, path))
            .bearer_auth(&self.token)
            .send()
            .await
            .expect("request");
    }

    async fn mcp_tools(&self) -> Vec<String> {
        self.get("/api/mcp")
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

    async fn server_row(&self, id: &str) -> Value {
        self.get("/api/mcp")
            .await
            .get("servers")
            .and_then(Value::as_array)
            .and_then(|servers| {
                servers
                    .iter()
                    .find(|server| server["id"] == json!(id))
                    .cloned()
            })
            .unwrap_or(Value::Null)
    }
}

fn fixture() -> String {
    format!(
        "{}/../../crates/kaal-mcp/tests/fixtures/mock_server.py",
        env!("CARGO_MANIFEST_DIR")
    )
}

#[tokio::test]
async fn starting_and_stopping_a_server_adds_and_removes_its_tools() {
    let harness = harness().await;
    let added = harness
        .post(
            "/api/mcp",
            json!({
                "name": "Fixture",
                "transport": "stdio",
                "command": "python3",
                "args": [fixture()],
                "trusted": true,
            }),
        )
        .await;
    assert_eq!(added["tools"], json!(2), "{added}");
    let id = added["server"]["id"]
        .as_str()
        .expect("server id")
        .to_string();

    let row = harness.server_row(&id).await;
    assert_eq!(row["running"], json!(true));
    assert_eq!(row["toolCount"], json!(2));

    let tools = harness.mcp_tools().await;
    assert!(tools.contains(&"mcp.fixture.echo".to_string()), "{tools:?}");
    assert!(tools.contains(&"mcp.fixture.add".to_string()), "{tools:?}");

    // Reconnecting must not duplicate registrations.
    let again = harness
        .post(&format!("/api/mcp/{id}/reconnect"), json!({}))
        .await;
    assert_eq!(again["tools"], json!(2), "{again}");
    assert_eq!(harness.server_row(&id).await["toolCount"], json!(2));
    assert_eq!(harness.mcp_tools().await.len(), 2);

    harness
        .post(&format!("/api/mcp/{id}/stop"), json!({}))
        .await;
    let row = harness.server_row(&id).await;
    assert_eq!(row["running"], json!(false));
    assert_eq!(
        row["toolCount"],
        json!(0),
        "a stopped server must not keep advertising tools"
    );
    assert!(harness.mcp_tools().await.is_empty());

    harness.delete(&format!("/api/mcp/{id}")).await;
    let servers = harness.get("/api/mcp").await["servers"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(servers.is_empty());
}

#[tokio::test]
async fn a_server_that_cannot_start_is_reported_and_left_disabled() {
    let harness = harness().await;
    let response = harness
        .client
        .post(format!("{}/api/mcp", harness.base))
        .bearer_auth(&harness.token)
        .json(&json!({
            "name": "Broken",
            "transport": "stdio",
            "command": "python3",
            "args": ["/nonexistent/mcp_server.py"],
            "trusted": false,
        }))
        .send()
        .await
        .expect("request");
    assert!(!response.status().is_success());
    assert!(harness.mcp_tools().await.is_empty());
}

#[tokio::test]
async fn invalid_server_configurations_are_rejected_before_spawning() {
    let harness = harness().await;
    let response = harness
        .client
        .post(format!("{}/api/mcp", harness.base))
        .bearer_auth(&harness.token)
        .json(&json!({"name": "", "transport": "stdio", "command": "python3"}))
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);

    let response = harness
        .client
        .post(format!("{}/api/mcp", harness.base))
        .bearer_auth(&harness.token)
        .json(&json!({"name": "Remote", "transport": "http", "url": "http://example.com/mcp"}))
        .send()
        .await
        .expect("request");
    assert_eq!(
        response.status(),
        reqwest::StatusCode::BAD_REQUEST,
        "plain http to a remote host must be refused"
    );
}
