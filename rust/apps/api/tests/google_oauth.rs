//! Google account API tests: the real router, the real SQLite database, the
//! real credential vault and a real loopback callback listener.
//!
//! The provider side is a deterministic transport double, so nothing leaves the
//! machine and the assertions are about what KAAL actually does: state
//! validation, PKCE, token storage, refresh, revocation and tool exposure.

use std::sync::Arc;
use std::time::Duration;

use kaal_ai::testing::{MockResponse, MockTransport};
use kaal_api::google_oauth::browser::RecordingBrowser;
use kaal_api::{AppState, router};
use kaal_security::{MemoryCredentialStore, SharedCredentialStore};
use serde_json::{Value, json};

const CLIENT_ID: &str = "123-abc.apps.googleusercontent.com";

struct Harness {
    base: String,
    token: String,
    client: reqwest::Client,
    opener: Arc<RecordingBrowser>,
    _dir: tempfile::TempDir,
}

async fn harness(responses: Vec<MockResponse>) -> Harness {
    let dir = tempfile::tempdir().expect("tempdir");
    let token = "google-token".to_string();
    let transport = MockTransport::new(responses);
    let http: Arc<dyn kaal_core::HttpTransport> = transport;
    // Per-test vault: the OS credential store is shared by every test process.
    let vault: SharedCredentialStore = Arc::new(MemoryCredentialStore::new());
    let state =
        AppState::bootstrap_with_services(dir.path().to_path_buf(), token.clone(), http, vault)
            .await
            .expect("state");
    let opener = Arc::new(RecordingBrowser::new());
    state.google.use_opener(opener.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    let serving = state.clone();
    tokio::spawn(async move {
        let _ = axum::serve(listener, router(serving)).await;
    });
    Harness {
        base: format!("http://{addr}"),
        token,
        client: reqwest::Client::new(),
        opener,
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

    async fn send(&self, method: &str, path: &str, body: Value) -> (reqwest::StatusCode, Value) {
        let request = match method {
            "POST" => self.client.post(format!("{}{}", self.base, path)),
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

    async fn post(&self, path: &str, body: Value) -> Value {
        let (status, value) = self.send("POST", path, body).await;
        assert!(
            status.is_success(),
            "POST {path} failed with {status}: {value}"
        );
        value
    }

    async fn configure_client(&self) {
        self.post(
            "/api/google/client",
            json!({"clientId": CLIENT_ID, "clientSecret": "not-a-real-secret"}),
        )
        .await;
    }

    async fn start_connect(&self, services: Value) -> Value {
        self.configure_client().await;
        self.post("/api/google/connect", json!({"services": services}))
            .await
    }

    async fn flow(&self, id: &str) -> Value {
        self.get(&format!("/api/google/flows/{id}")).await
    }

    async fn wait_for_flow(&self, id: &str) -> Value {
        for _ in 0..200 {
            let flow = self.flow(id).await;
            if flow["status"] != "pending" {
                return flow;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("flow {id} never finished");
    }

    async fn tool_names(&self) -> Vec<String> {
        self.get("/api/tools")
            .await
            .get("tools")
            .and_then(Value::as_array)
            .expect("tools array")
            .iter()
            .filter_map(|tool| tool["name"].as_str().map(str::to_string))
            .collect()
    }
}

/// Pull one query parameter out of the authorization URL.
fn query_param(url: &str, name: &str) -> String {
    let query = url.split_once('?').map(|(_, query)| query).unwrap_or("");
    for pair in query.split('&') {
        if let Some((key, value)) = pair.split_once('=')
            && key == name
        {
            return value
                .replace("%2F", "/")
                .replace("%3A", ":")
                .replace("%40", "@");
        }
    }
    panic!("{name} is missing from {url}");
}

#[tokio::test]
async fn a_fresh_install_has_no_google_configuration() {
    let harness = harness(vec![]).await;
    let account = harness.get("/api/google/account").await;
    assert_eq!(account["configured"], false);
    assert_eq!(account["connected"], false);
    assert_eq!(account["status"], "disconnected");
    assert_eq!(account["clientId"], Value::Null);
    assert!(
        account["configError"]
            .as_str()
            .unwrap()
            .contains("OAuth client id")
    );
    assert!(
        account["permissionsUrl"]
            .as_str()
            .unwrap()
            .contains("myaccount.google.com")
    );
    let services = account["services"].as_array().unwrap();
    assert_eq!(services.len(), 4);
    assert!(
        services
            .iter()
            .all(|service| service["authorized"] == false)
    );
    assert!(
        services
            .iter()
            .all(|service| service["status"] == "not_authorized")
    );
    // Only the identity permissions are listed on a fresh install.
    let permissions = account["permissions"].as_array().unwrap();
    assert_eq!(permissions.len(), 7);
    assert!(
        permissions
            .iter()
            .filter(|permission| permission["service"] == Value::Null)
            .all(|permission| permission["granted"] == false)
    );
}

#[tokio::test]
async fn a_client_id_is_validated_before_it_is_saved() {
    let harness = harness(vec![]).await;
    let (status, body) = harness
        .send(
            "POST",
            "/api/google/client",
            json!({"clientId": "not-a-client-id"}),
        )
        .await;
    assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("apps.googleusercontent.com")
    );

    let saved = harness
        .post(
            "/api/google/client",
            json!({"clientId": CLIENT_ID, "clientSecret": "top-secret-value"}),
        )
        .await;
    assert_eq!(saved["configured"], true);
    assert_eq!(saved["clientId"], CLIENT_ID);
    assert_eq!(saved["source"], "saved");
    assert_eq!(saved["hasSecret"], true);
    assert!(!saved.to_string().contains("top-secret-value"));

    let view = harness.get("/api/google/client").await;
    assert_eq!(view["hasSecret"], true);
    assert!(!view.to_string().contains("top-secret-value"));

    let account = harness.get("/api/google/account").await;
    assert_eq!(account["configured"], true);
    assert_eq!(account["clientId"], CLIENT_ID);
}

#[tokio::test]
async fn connecting_opens_the_system_browser_with_pkce_and_a_loopback_redirect() {
    let harness = harness(vec![]).await;
    let flow = harness.start_connect(json!([])).await;

    assert_eq!(flow["status"], "pending");
    let auth_url = flow["authUrl"].as_str().unwrap();
    assert!(auth_url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
    assert!(auth_url.contains("code_challenge_method=S256"));
    assert!(auth_url.contains("access_type=offline"));
    assert!(auth_url.contains("include_granted_scopes=true"));
    assert!(auth_url.contains("scope=openid%20email%20profile"));
    assert!(
        !auth_url.contains("gmail.modify"),
        "a basic sign-in must not ask for service permissions"
    );

    let redirect = flow["redirectUri"].as_str().unwrap();
    assert!(redirect.starts_with("http://127.0.0.1:"), "{redirect}");
    assert!(redirect.ends_with("/oauth2callback"), "{redirect}");
    assert!(flow["openError"].is_null(), "the recorder accepts the URL");

    // The URL went to the operating system's default browser, not an iframe.
    assert_eq!(harness.opener.opened(), vec![auth_url.to_string()]);

    let polled = harness.flow(flow["id"].as_str().unwrap()).await;
    assert_eq!(polled["status"], "pending");
    assert_eq!(polled["redirectUri"], redirect);
}

#[tokio::test]
async fn a_callback_with_the_wrong_state_never_connects_the_account() {
    let harness = harness(vec![
        MockResponse::json(
            json!({"access_token": "at", "refresh_token": "rt", "scope": "openid email profile"}),
        ),
        MockResponse::json(json!({"sub": "s", "email": "me@example.com", "email_verified": true})),
    ])
    .await;
    let flow = harness.start_connect(json!([])).await;
    let redirect = flow["redirectUri"].as_str().unwrap().to_string();
    let id = flow["id"].as_str().unwrap().to_string();

    let response = harness
        .client
        .get(format!("{redirect}?code=stolen&state=attacker"))
        .send()
        .await
        .expect("callback");
    assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);
    assert_eq!(harness.flow(&id).await["status"], "pending");
    assert_eq!(harness.get("/api/google/account").await["connected"], false);

    // The real redirect still completes, and the flow is single use.
    let state = query_param(flow["authUrl"].as_str().unwrap(), "state");
    let ok = harness
        .client
        .get(format!("{redirect}?code=good-code&state={state}"))
        .send()
        .await
        .expect("callback");
    assert!(ok.status().is_success());
    let finished = harness.wait_for_flow(&id).await;
    assert_eq!(finished["status"], "succeeded", "{finished}");
    assert_eq!(finished["email"], "me@example.com");
}

#[tokio::test]
async fn a_successful_sign_in_shows_the_email_and_keeps_tokens_server_side() {
    let harness = harness(vec![
        MockResponse::json(json!({
            "access_token": "at-secret",
            "refresh_token": "rt-secret",
            "scope": "openid email profile"
        })),
        MockResponse::json(json!({
            "sub": "sub-1",
            "email": "me@example.com",
            "email_verified": true,
            "name": "Me"
        })),
    ])
    .await;
    let flow = harness.start_connect(json!([])).await;
    let redirect = flow["redirectUri"].as_str().unwrap().to_string();
    let state = query_param(flow["authUrl"].as_str().unwrap(), "state");
    harness
        .client
        .get(format!("{redirect}?code=code-1&state={state}"))
        .send()
        .await
        .expect("callback");

    let finished = harness.wait_for_flow(flow["id"].as_str().unwrap()).await;
    assert_eq!(finished["status"], "succeeded", "{finished}");

    let account = harness.get("/api/google/account").await;
    assert_eq!(account["connected"], true);
    assert_eq!(account["status"], "connected");
    assert_eq!(account["email"], "me@example.com");
    assert_eq!(account["name"], "Me");
    assert!(
        account["scopes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|scope| scope == "openid")
    );
    // No token material in anything the page can read.
    let rendered = account.to_string();
    assert!(!rendered.contains("rt-secret"), "{rendered}");
    assert!(!rendered.contains("at-secret"), "{rendered}");
    assert!(!rendered.contains("refresh"), "{rendered}");

    // Identity scopes alone expose no Google tools.
    assert!(
        !harness
            .tool_names()
            .await
            .iter()
            .any(|name| name.starts_with("integration.gmail"))
    );

    // A second sign-in for a service adds only that service's scope.
    let gmail_flow = harness
        .post("/api/google/services/gmail/authorize", json!({}))
        .await;
    let scopes = query_param(gmail_flow["authUrl"].as_str().unwrap(), "scope")
        .replace("%20", " ")
        .replace("%3A", ":")
        .replace("%2F", "/");
    assert!(scopes.contains("gmail.modify"), "{scopes}");
    assert!(scopes.contains("openid"), "{scopes}");
    assert!(!scopes.contains("calendar"), "{scopes}");
}

#[tokio::test]
async fn a_denied_consent_is_reported_as_cancelled() {
    let harness = harness(vec![]).await;
    let flow = harness.start_connect(json!([])).await;
    let redirect = flow["redirectUri"].as_str().unwrap().to_string();
    let state = query_param(flow["authUrl"].as_str().unwrap(), "state");
    let response = harness
        .client
        .get(format!(
            "{redirect}?error=access_denied&error_description=User%20denied&state={state}"
        ))
        .send()
        .await
        .expect("callback");
    assert!(response.status().is_success());

    let finished = harness.wait_for_flow(flow["id"].as_str().unwrap()).await;
    assert_eq!(finished["status"], "cancelled", "{finished}");
    assert!(finished["error"].as_str().unwrap().contains("declined"));
    assert_eq!(harness.get("/api/google/account").await["connected"], false);
}

#[tokio::test]
async fn a_pending_flow_can_be_cancelled() {
    let harness = harness(vec![]).await;
    let flow = harness.start_connect(json!([])).await;
    let id = flow["id"].as_str().unwrap().to_string();
    let cancelled = harness
        .post(&format!("/api/google/flows/{id}/cancel"), json!({}))
        .await;
    assert_eq!(cancelled["status"], "cancelled");
    assert_eq!(harness.flow(&id).await["status"], "cancelled");

    let (status, _) = harness
        .send("POST", "/api/google/flows/missing/cancel", json!({}))
        .await;
    assert_eq!(status, reqwest::StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn services_cannot_be_authorized_before_the_account_exists() {
    let harness = harness(vec![]).await;
    let (status, body) = harness
        .send("POST", "/api/google/services/gmail/authorize", json!({}))
        .await;
    assert_eq!(status, reqwest::StatusCode::UNAUTHORIZED);
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Connect a Google account first")
    );

    let (status, body) = harness
        .send(
            "POST",
            "/api/google/connect",
            json!({"services": ["myspace"]}),
        )
        .await;
    assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("myspace")
    );
}

#[tokio::test]
async fn a_missing_client_id_blocks_the_flow_with_an_actionable_error() {
    let harness = harness(vec![]).await;
    let (status, body) = harness
        .send("POST", "/api/google/connect", json!({"services": []}))
        .await;
    assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
    let message = body["error"]["message"].as_str().unwrap();
    assert!(message.contains("OAuth client id"), "{message}");
    assert!(message.contains("GOOGLE_ACCOUNT.md"), "{message}");
    assert!(harness.opener.opened().is_empty());
}

#[tokio::test]
async fn a_connected_service_exposes_tools_and_disconnect_revokes_them() {
    let harness = harness(vec![
        MockResponse::json(json!({
            "access_token": "at-1",
            "refresh_token": "rt-secret",
            "scope": "openid email profile https://www.googleapis.com/auth/gmail.modify"
        })),
        MockResponse::json(json!({
            "sub": "sub-1", "email": "me@example.com", "email_verified": true
        })),
        // Verifying Gmail builds a connector: refresh, then the profile call.
        MockResponse::json(json!({"access_token": "at-2", "expires_in": 3600})),
        MockResponse::json(json!({"emailAddress": "me@example.com"})),
        // And the revocation when the account is disconnected.
        MockResponse::raw(200, ""),
    ])
    .await;
    let flow = harness.start_connect(json!(["gmail"])).await;
    let redirect = flow["redirectUri"].as_str().unwrap().to_string();
    let state = query_param(flow["authUrl"].as_str().unwrap(), "state");
    harness
        .client
        .get(format!("{redirect}?code=code-1&state={state}"))
        .send()
        .await
        .expect("callback");
    assert_eq!(
        harness.wait_for_flow(flow["id"].as_str().unwrap()).await["status"],
        "succeeded"
    );

    let account = harness.get("/api/google/account").await;
    let gmail = account["services"]
        .as_array()
        .unwrap()
        .iter()
        .find(|service| service["kind"] == "gmail")
        .expect("gmail row")
        .clone();
    assert_eq!(gmail["authorized"], true);
    assert_eq!(gmail["connected"], true);
    assert!(
        gmail["actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action == "list_messages")
    );
    assert!(
        harness
            .tool_names()
            .await
            .contains(&"integration.gmail.list_messages".to_string())
    );

    // The integration row never leaks the token or the client secret.
    let integrations = harness.get("/api/integrations").await;
    let rendered = integrations.to_string();
    assert!(!rendered.contains("rt-secret"), "{rendered}");
    assert!(!rendered.contains("not-a-real-secret"), "{rendered}");
    let gmail_row = integrations["configured"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["kind"] == "gmail")
        .unwrap();
    assert_eq!(gmail_row["settings"]["account_email"], "me@example.com");
    assert!(gmail_row["settings"].get("granted_scopes").is_some());

    let report = harness.post("/api/google/disconnect", json!({})).await;
    assert_eq!(report["revoked"], true);
    assert_eq!(report["services"], json!(["gmail"]));
    assert_eq!(report["account"]["connected"], false);
    assert!(
        !harness
            .tool_names()
            .await
            .iter()
            .any(|name| name.starts_with("integration.gmail")),
        "disconnect must remove the agent tools"
    );
    let after = harness.get("/api/google/account").await;
    assert_eq!(after["email"], Value::Null);
    assert_eq!(after["status"], "disconnected");
}

#[tokio::test]
async fn refresh_reports_a_revoked_grant_instead_of_pretending() {
    let harness = harness(vec![
        MockResponse::json(json!({
            "access_token": "at-1",
            "refresh_token": "rt-secret",
            "scope": "openid email profile"
        })),
        MockResponse::json(json!({
            "sub": "sub-1", "email": "me@example.com", "email_verified": true
        })),
        MockResponse::raw(400, "{\"error\":\"invalid_grant\"}"),
    ])
    .await;
    let flow = harness.start_connect(json!([])).await;
    let redirect = flow["redirectUri"].as_str().unwrap().to_string();
    let state = query_param(flow["authUrl"].as_str().unwrap(), "state");
    harness
        .client
        .get(format!("{redirect}?code=code-1&state={state}"))
        .send()
        .await
        .expect("callback");
    harness.wait_for_flow(flow["id"].as_str().unwrap()).await;

    let (status, body) = harness.send("POST", "/api/google/refresh", json!({})).await;
    assert_eq!(status, reqwest::StatusCode::UNAUTHORIZED);
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Re-authorise")
    );
    let account = harness.get("/api/google/account").await;
    assert_eq!(account["status"], "expired");
    assert!(
        account["lastError"]
            .as_str()
            .unwrap()
            .contains("Re-authorise")
    );
}

#[tokio::test]
async fn google_never_uses_the_embedded_oauth_window() {
    let harness = harness(vec![]).await;
    let providers = harness.get("/api/integrations/oauth/providers").await;
    let kinds: Vec<&str> = providers["providers"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|provider| provider["kind"].as_str())
        .collect();
    assert!(!kinds.contains(&"gmail"), "{kinds:?}");
    assert!(kinds.contains(&"onedrive"), "{kinds:?}");

    let (status, body) = harness
        .send(
            "POST",
            "/api/integrations/oauth/start",
            json!({
                "kind": "gmail",
                "clientId": CLIENT_ID,
                "clientSecret": "secret",
                "redirectUri": "http://127.0.0.1:1/api/integrations/oauth/callback"
            }),
        )
        .await;
    assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("native Google sign-in")
    );
}

#[tokio::test]
async fn a_partial_google_connection_is_visible_in_the_integrations_list() {
    let harness = harness(vec![]).await;
    // Directly saving a Google integration without the account grant keeps the
    // row honest: configured, but not connected and no tools.
    let (status, body) = harness
        .send(
            "POST",
            "/api/integrations",
            json!({"kind": "google_calendar", "name": "Google Calendar", "settings": {"client_secret": "leak-me"}}),
        )
        .await;
    assert!(status.is_success(), "{status}: {body}");
    assert_eq!(body["connected"], false);
    assert!(
        body["integration"]["settings"]
            .get("client_secret")
            .is_none(),
        "a pasted client secret must never be stored"
    );
    assert!(
        body["error"].as_str().unwrap().contains("Google account"),
        "{body}"
    );

    let rows = harness.get("/api/integrations").await;
    assert!(
        !rows.to_string().contains("leak-me"),
        "a pasted client secret must never be echoed"
    );
}
