//! Mid-task steering, pause/resume, and takeover controller.
//!
//! Cloneable `Arc`-backed handle shared between the UI/voice layer and a
//! running `AgentRuntime::run` loop.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::Mutex;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

/// Shared controller for live user steering notes, pause/resume, and takeover.
#[derive(Clone, Debug, Default)]
pub struct SteeringController {
    inner: Arc<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    notes: Mutex<VecDeque<String>>,
    paused: AtomicBool,
    takeover: AtomicBool,
    notify: Notify,
}

impl SteeringController {
    /// Create a new steering controller in the running (unpaused) state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Queue a live steering note (e.g., partial speech or user correction)
    /// to be injected before the next planning turn.
    pub fn push_steering(&self, note: impl Into<String>) {
        let note = note.into();
        let trimmed = note.trim();
        if !trimmed.is_empty() {
            self.inner.notes.lock().push_back(trimmed.to_string());
        }
    }

    /// Drain all queued steering notes in FIFO order.
    pub fn drain_steering(&self) -> Vec<String> {
        self.inner.notes.lock().drain(..).collect()
    }

    /// Pause the agent loop before its next planning turn.
    pub fn pause(&self) {
        self.inner.paused.store(true, Ordering::SeqCst);
    }

    /// Resume a paused agent loop and wake any waiting tasks.
    pub fn resume(&self) {
        self.inner.paused.store(false, Ordering::SeqCst);
        self.inner.notify.notify_waiters();
    }

    /// Whether the controller is currently paused.
    pub fn is_paused(&self) -> bool {
        self.inner.paused.load(Ordering::SeqCst)
    }

    /// Block asynchronously while paused. Returns `false` if `cancel` fires
    /// before resuming (or is already cancelled).
    pub async fn wait_if_paused(&self, cancel: &CancellationToken) -> bool {
        while self.is_paused() {
            if cancel.is_cancelled() {
                return false;
            }
            let notified = self.inner.notify.notified();
            // Re-check after registering the waiter to avoid missed wakeups.
            if !self.is_paused() {
                break;
            }
            if cancel.is_cancelled() {
                return false;
            }
            tokio::select! {
                _ = cancel.cancelled() => return false,
                _ = notified => {}
            }
        }
        !cancel.is_cancelled()
    }

    /// Signal that the user wants to take over control from the agent.
    pub fn request_takeover(&self) {
        self.inner.takeover.store(true, Ordering::SeqCst);
    }

    /// Whether a user takeover has been requested.
    pub fn takeover_requested(&self) -> bool {
        self.inner.takeover.load(Ordering::SeqCst)
    }

    /// Clear any pending takeover flag.
    pub fn clear_takeover(&self) {
        self.inner.takeover.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn steering_notes_drain_fifo() {
        let controller = SteeringController::new();
        controller.push_steering("first");
        controller.push_steering("   ");
        controller.push_steering("second");
        controller.push_steering("third");

        assert_eq!(
            controller.drain_steering(),
            vec!["first", "second", "third"]
        );
        assert!(controller.drain_steering().is_empty());
    }

    #[tokio::test]
    async fn pause_and_resume_unblocks_waiter() {
        let controller = SteeringController::new();
        controller.pause();
        assert!(controller.is_paused());

        let cancel = CancellationToken::new();
        let handle_ctrl = controller.clone();
        let handle_cancel = cancel.clone();
        let waiter = tokio::spawn(async move { handle_ctrl.wait_if_paused(&handle_cancel).await });

        tokio::time::sleep(Duration::from_millis(25)).await;
        assert!(!waiter.is_finished());

        controller.resume();
        assert!(!controller.is_paused());

        let resumed = tokio::time::timeout(Duration::from_secs(1), waiter)
            .await
            .expect("waiter should unblock on resume")
            .expect("task should not panic");
        assert!(resumed);
    }

    #[tokio::test]
    async fn cancel_unblocks_while_paused() {
        let controller = SteeringController::new();
        controller.pause();

        let cancel = CancellationToken::new();
        let handle_ctrl = controller.clone();
        let handle_cancel = cancel.clone();
        let waiter = tokio::spawn(async move { handle_ctrl.wait_if_paused(&handle_cancel).await });

        tokio::time::sleep(Duration::from_millis(25)).await;
        cancel.cancel();

        let resumed = tokio::time::timeout(Duration::from_secs(1), waiter)
            .await
            .expect("waiter should unblock on cancel")
            .expect("task should not panic");
        assert!(!resumed);
    }

    #[test]
    fn takeover_flag_lifecycle() {
        let controller = SteeringController::new();
        assert!(!controller.takeover_requested());

        controller.request_takeover();
        assert!(controller.takeover_requested());

        controller.clear_takeover();
        assert!(!controller.takeover_requested());
    }
}
