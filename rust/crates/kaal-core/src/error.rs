use std::fmt;

use serde::{Deserialize, Serialize};

pub type Result<T> = std::result::Result<T, KaalError>;

/// Structured error used across every KAAL crate. Variants are deliberately
/// coarse: callers branch on `retryable`, `requires_user_action` and `kind`.
#[derive(Debug, Clone, thiserror::Error, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KaalError {
    #[error("configuration error: {0}")]
    Config(String),
    #[error("storage error: {0}")]
    Storage(String),
    #[error("network error: {0}")]
    Network(String),
    #[error("provider error: {0}")]
    Provider(String),
    #[error("rate limited (retry after {retry_after_ms} ms): {message}")]
    RateLimited {
        retry_after_ms: u64,
        message: String,
    },
    #[error("authentication failed: {0}")]
    Auth(String),
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    #[error("approval required: {0}")]
    ApprovalRequired(String),
    #[error("tool error: {0}")]
    Tool(String),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("operation cancelled")]
    Cancelled,
    #[error("timed out after {0} ms")]
    Timeout(u64),
    #[error("unsupported on this platform: {0}")]
    Unsupported(String),
    #[error("blocked by policy: {0}")]
    Blocked(String),
    #[error("internal error: {0}")]
    Internal(String),
}

impl KaalError {
    pub fn retryable(&self) -> bool {
        match self {
            KaalError::Network(_) | KaalError::Timeout(_) | KaalError::RateLimited { .. } => true,
            KaalError::Provider(msg) => {
                let lower = msg.to_ascii_lowercase();
                lower.contains("overloaded")
                    || lower.contains("temporarily unavailable")
                    || lower.contains("503")
                    || lower.contains("502")
            }
            _ => false,
        }
    }

    /// True when only the user can resolve the condition (missing key,
    /// revoked permission, explicit approval).
    pub fn requires_user_action(&self) -> bool {
        matches!(
            self,
            KaalError::Auth(_) | KaalError::PermissionDenied(_) | KaalError::ApprovalRequired(_)
        )
    }

    pub fn kind(&self) -> &'static str {
        match self {
            KaalError::Config(_) => "config",
            KaalError::Storage(_) => "storage",
            KaalError::Network(_) => "network",
            KaalError::Provider(_) => "provider",
            KaalError::RateLimited { .. } => "rate_limited",
            KaalError::Auth(_) => "auth",
            KaalError::PermissionDenied(_) => "permission_denied",
            KaalError::ApprovalRequired(_) => "approval_required",
            KaalError::Tool(_) => "tool",
            KaalError::InvalidInput(_) => "invalid_input",
            KaalError::NotFound(_) => "not_found",
            KaalError::Cancelled => "cancelled",
            KaalError::Timeout(_) => "timeout",
            KaalError::Unsupported(_) => "unsupported",
            KaalError::Blocked(_) => "blocked",
            KaalError::Internal(_) => "internal",
        }
    }
}

impl From<sqlx::Error> for KaalError {
    fn from(value: sqlx::Error) -> Self {
        KaalError::Storage(value.to_string())
    }
}

impl From<reqwest::Error> for KaalError {
    fn from(value: reqwest::Error) -> Self {
        if value.is_timeout() {
            KaalError::Timeout(0)
        } else if value.is_status() {
            KaalError::Network(format!("http status error: {value}"))
        } else {
            KaalError::Network(value.to_string())
        }
    }
}

impl From<serde_json::Error> for KaalError {
    fn from(value: serde_json::Error) -> Self {
        KaalError::InvalidInput(format!("invalid JSON: {value}"))
    }
}

impl From<std::io::Error> for KaalError {
    fn from(value: std::io::Error) -> Self {
        KaalError::Storage(value.to_string())
    }
}

/// Wrapper that renders an error without leaking secret-looking material.
pub struct Redacted<'a>(pub &'a KaalError);

impl fmt::Display for Redacted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", crate::text::redact_secrets(&self.0.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_retryable_errors() {
        assert!(KaalError::Network("reset".into()).retryable());
        assert!(
            KaalError::RateLimited {
                retry_after_ms: 10,
                message: "slow down".into()
            }
            .retryable()
        );
        assert!(!KaalError::Auth("bad key".into()).retryable());
        assert!(KaalError::Auth("bad key".into()).requires_user_action());
        assert_eq!(KaalError::Cancelled.kind(), "cancelled");
    }

    #[test]
    fn redacts_in_display_wrapper() {
        let err = KaalError::Config("api_key=sk-abcdefghijklmnopqrstuvwx".into());
        let rendered = Redacted(&err).to_string();
        assert!(!rendered.contains("sk-abcdefghijklmnopqrstuvwx"));
        assert!(rendered.contains("[REDACTED]"));
    }
}
