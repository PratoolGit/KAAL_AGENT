//! Voice API tests. They run the real router against a temporary data
//! directory: no cloud keys, no whisper install, so every assertion is about
//! what the machine can honestly promise.

use std::sync::Arc;

use kaal_api::{AppState, router};
use reqwest::StatusCode;
use serde_json::{Value, json};

struct Harness {
    base: String,
    token: String,
    client: reqwest::Client,
    _dir: tempfile::TempDir,
}

async fn harness() -> Harness {
    let dir = tempfile::tempdir().expect("tempdir");
    let token = "voice-token".to_string();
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
            other => panic!("unsupported method {other}"),
        };
        let response = request
            .bearer_auth(&self.token)
            .json(&body)
            .send()
            .await
            .expect("request");
        let status = response.status();
        (status, response.json().await.unwrap_or(Value::Null))
    }
}

fn error_code(body: &Value) -> &str {
    body["error"]["code"].as_str().unwrap_or_default()
}

fn error_message(body: &Value) -> String {
    body["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

#[tokio::test]
async fn status_never_promises_a_provider_that_is_not_installed() {
    let harness = harness().await;
    let status = harness.get("/api/voice/status").await;
    let capabilities = &status["capabilities"];
    assert_eq!(capabilities["freeStt"], json!(false));
    assert_eq!(capabilities["freeTts"], json!(false));
    assert!(!capabilities["note"].as_str().unwrap_or_default().is_empty());
    let providers = capabilities["providers"].as_array().expect("providers");
    assert!(providers.len() >= 4);
    assert!(
        providers
            .iter()
            .all(|provider| provider["available"] == json!(false)),
        "nothing is installed, so nothing may be advertised as available"
    );
    assert_eq!(capabilities["local"]["available"], json!(false));
}

#[tokio::test]
async fn status_believes_the_webview_about_system_voices() {
    let harness = harness().await;
    let status = harness
        .get("/api/voice/status?systemTts=true&systemStt=false")
        .await;
    let capabilities = &status["capabilities"];
    assert_eq!(capabilities["freeTts"], json!(true));
    assert_eq!(capabilities["freeStt"], json!(false));
    let browser = capabilities["providers"]
        .as_array()
        .expect("providers")
        .iter()
        .find(|provider| provider["id"] == json!("browser"))
        .cloned()
        .expect("browser provider");
    assert_eq!(browser["available"], json!(true));
    assert_eq!(browser["requiresKey"], json!(false));
}

#[tokio::test]
async fn the_window_recognizer_is_not_exposed_as_a_server_endpoint() {
    let harness = harness().await;
    let (status, body) = harness
        .send(
            "POST",
            "/api/voice/transcribe",
            json!({ "audioBase64": "AAAA", "mime": "audio/wav", "provider": "browser" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(&body), "invalid_input");
    assert!(error_message(&body).contains("runs in the window"));
}

#[tokio::test]
async fn auto_transcription_without_any_engine_explains_the_choices() {
    let harness = harness().await;
    let (status, body) = harness
        .send(
            "POST",
            "/api/voice/transcribe",
            json!({ "audioBase64": "AAAA", "mime": "audio/wav", "provider": "auto" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(&body), "not_configured");
    let message = error_message(&body);
    assert!(message.contains("no speech recognizer"), "{message}");
    assert!(message.contains("OpenAI"), "{message}");
}

#[tokio::test]
async fn transcription_rejects_broken_audio_and_unknown_providers() {
    let harness = harness().await;
    let (status, body) = harness
        .send(
            "POST",
            "/api/voice/transcribe",
            json!({ "audioBase64": "not base64!!", "mime": "audio/wav" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(error_message(&body).contains("base64"));

    let (status, body) = harness
        .send(
            "POST",
            "/api/voice/transcribe",
            json!({ "audioBase64": "AAAA", "provider": "telepathy" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(error_message(&body).contains("telepathy"));
}

#[tokio::test]
async fn empty_recordings_are_refused_before_any_network_call() {
    let harness = harness().await;
    let (status, body) = harness
        .send(
            "POST",
            "/api/voice/transcribe",
            json!({ "audioBase64": "" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(error_message(&body).contains("no audio"));
}

#[tokio::test]
async fn the_local_probe_points_at_a_real_models_folder() {
    let harness = harness().await;
    let body = harness.get("/api/voice/local").await;
    assert_eq!(body["local"]["available"], json!(false));
    assert!(
        !body["local"]["detail"]
            .as_str()
            .unwrap_or_default()
            .is_empty()
    );
    let dir = body["modelsDir"].as_str().expect("modelsDir");
    assert!(dir.ends_with("models"), "{dir}");
}

#[tokio::test]
async fn voice_preferences_round_trip_and_are_clamped() {
    let harness = harness().await;
    let (status, _) = harness
        .send(
            "PATCH",
            "/api/settings",
            json!({ "voice": { "speechRate": 9.0, "volume": -3.0, "wakeWord": "  Hey KAAL ", "autoSpeak": true } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let saved = harness.get("/api/settings").await;
    let voice = &saved["settings"]["voice"];
    assert_eq!(voice["speechRate"], json!(2.0));
    assert_eq!(voice["volume"], json!(0.0));
    assert_eq!(voice["wakeWord"], json!("hey kaal"));
    assert_eq!(voice["autoSpeak"], json!(true));

    // A second patch keeps the earlier values instead of resetting them.
    let (status, _) = harness
        .send(
            "PATCH",
            "/api/settings",
            json!({ "voice": { "bargeIn": false } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let saved = harness.get("/api/settings").await;
    let voice = &saved["settings"]["voice"];
    assert_eq!(voice["autoSpeak"], json!(true));
    assert_eq!(voice["bargeIn"], json!(false));
    assert_eq!(voice["speechRate"], json!(2.0));
}

#[tokio::test]
async fn voice_routes_require_the_session_token() {
    let harness = harness().await;
    let response = harness
        .client
        .get(format!("{}/api/voice/status", harness.base))
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}
