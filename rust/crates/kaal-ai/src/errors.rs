//! Normalization of provider HTTP failures into `KaalError`.

use kaal_core::{KaalError, text::redact_secrets, text::truncate_chars};
use serde_json::Value;

/// Extract a human-readable message from an OpenAI/Anthropic/Gemini error body.
pub fn error_message(body: &str) -> String {
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    let message = parsed
        .as_ref()
        .and_then(|v| {
            v.pointer("/error/message")
                .or_else(|| v.pointer("/error/status"))
                .or_else(|| v.get("message"))
        })
        .and_then(|v| v.as_str())
        .unwrap_or(body);
    truncate_chars(&redact_secrets(message), 400)
}

pub fn normalize_http_error(status: u16, body: &str) -> KaalError {
    let message = error_message(body);
    match status {
        401 | 403 => KaalError::Auth(message),
        404 => KaalError::NotFound(message),
        408 => KaalError::Timeout(0),
        413 => KaalError::InvalidInput(format!("prompt too large: {message}")),
        429 => KaalError::RateLimited {
            retry_after_ms: 2_000,
            message,
        },
        400 | 422 => KaalError::InvalidInput(message),
        _ => KaalError::Provider(format!("HTTP {status}: {message}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_status_codes() {
        assert!(matches!(
            normalize_http_error(401, "{}"),
            KaalError::Auth(_)
        ));
        assert!(matches!(
            normalize_http_error(429, "{}"),
            KaalError::RateLimited { .. }
        ));
        assert!(matches!(
            normalize_http_error(503, "{}"),
            KaalError::Provider(_)
        ));
    }

    #[test]
    fn extracts_and_redacts_messages() {
        let err = normalize_http_error(
            401,
            r#"{"error":{"message":"bad key sk-abcdefghijklmnopqrst"}}"#,
        );
        assert!(err.to_string().contains("bad key"));
        assert!(!err.to_string().contains("sk-abcdefghijklmnopqrst"));
    }
}
