//! Retry policy with exponential backoff and rate-limit awareness.

use std::future::Future;
use std::time::Duration;

use kaal_core::{KaalError, Result};

#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            base_delay_ms: 500,
            max_delay_ms: 8_000,
        }
    }
}

impl RetryPolicy {
    pub fn delay_for(&self, attempt: u32, error: &KaalError) -> Duration {
        if let KaalError::RateLimited { retry_after_ms, .. } = error {
            return Duration::from_millis((*retry_after_ms).min(self.max_delay_ms));
        }
        let exponential = self
            .base_delay_ms
            .saturating_mul(1u64 << attempt.min(6))
            .min(self.max_delay_ms);
        Duration::from_millis(exponential)
    }
}

/// Run `operation` until it succeeds, returns a non-retryable error, or the
/// attempt budget is exhausted. `operation` receives the zero-based attempt.
pub async fn with_retry<F, Fut, T>(policy: RetryPolicy, mut operation: F) -> Result<T>
where
    F: FnMut(u32) -> Fut,
    Fut: Future<Output = Result<T>>,
{
    let mut last_error: Option<KaalError> = None;
    for attempt in 0..policy.max_attempts {
        match operation(attempt).await {
            Ok(value) => return Ok(value),
            Err(error) => {
                if !error.retryable() || attempt + 1 >= policy.max_attempts {
                    return Err(error);
                }
                let delay = policy.delay_for(attempt, &error);
                tracing::warn!(
                    attempt = attempt + 1,
                    delay_ms = delay.as_millis() as u64,
                    error = %kaal_core::Redacted(&error),
                    "retrying provider request"
                );
                tokio::time::sleep(delay).await;
                last_error = Some(error);
            }
        }
    }
    Err(last_error.unwrap_or_else(|| KaalError::Internal("retry loop exhausted".into())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[tokio::test(start_paused = true)]
    async fn retries_retryable_errors_then_succeeds() {
        let calls = Cell::new(0u32);
        let policy = RetryPolicy {
            max_attempts: 3,
            base_delay_ms: 10,
            max_delay_ms: 100,
        };
        let result: Result<&str> = with_retry(policy, |_| {
            calls.set(calls.get() + 1);
            async {
                if calls.get() < 3 {
                    Err(KaalError::Network("connection reset".into()))
                } else {
                    Ok("done")
                }
            }
        })
        .await;
        assert_eq!(result.unwrap(), "done");
        assert_eq!(calls.get(), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn does_not_retry_auth_errors() {
        let calls = Cell::new(0u32);
        let result: Result<()> = with_retry(RetryPolicy::default(), |_| {
            calls.set(calls.get() + 1);
            async { Err(KaalError::Auth("invalid key".into())) }
        })
        .await;
        assert!(result.is_err());
        assert_eq!(calls.get(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn gives_up_after_max_attempts() {
        let calls = Cell::new(0u32);
        let policy = RetryPolicy {
            max_attempts: 2,
            base_delay_ms: 1,
            max_delay_ms: 10,
        };
        let result: Result<()> = with_retry(policy, |_| {
            calls.set(calls.get() + 1);
            async {
                Err(KaalError::RateLimited {
                    retry_after_ms: 5,
                    message: "slow".into(),
                })
            }
        })
        .await;
        assert!(result.is_err());
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn rate_limit_delay_is_honoured() {
        let policy = RetryPolicy::default();
        let delay = policy.delay_for(
            0,
            &KaalError::RateLimited {
                retry_after_ms: 1_500,
                message: String::new(),
            },
        );
        assert_eq!(delay, Duration::from_millis(1_500));
    }
}
