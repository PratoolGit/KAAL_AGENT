//! 3-turn no-progress detector (BUA Dive pattern).
//!
//! Tracks a canonical signature of each turn's tool calls and observation
//! hint. When the same signature repeats for `max_stalled_turns` consecutive
//! turns, the detector signals that the loop is stalled and should abort.

use std::collections::BTreeMap;

use kaal_core::ToolCall;
use serde_json::Value;

/// Detects consecutive identical turns making no observable progress.
#[derive(Debug, Clone)]
pub struct NoProgressDetector {
    max_stalled_turns: usize,
    last_signature: Option<String>,
    stalled_turns: usize,
}

impl Default for NoProgressDetector {
    fn default() -> Self {
        Self::new(3)
    }
}

impl NoProgressDetector {
    /// Create a detector that trips once `max_stalled_turns` consecutive
    /// turns produce the same canonical signature.
    pub fn new(max_stalled_turns: usize) -> Self {
        Self {
            max_stalled_turns: max_stalled_turns.max(1),
            last_signature: None,
            stalled_turns: 0,
        }
    }

    /// Configured consecutive-turn threshold before tripping.
    pub fn max_stalled_turns(&self) -> usize {
        self.max_stalled_turns
    }

    /// Current consecutive-turn streak length for the latest signature.
    pub fn stalled_turns(&self) -> usize {
        self.stalled_turns
    }

    /// Record a planning/execution turn and return `true` if the loop is stalled.
    pub fn record_turn(&mut self, tool_calls: &[ToolCall], observation_hint: &str) -> bool {
        let signature = turn_signature(tool_calls, observation_hint);
        if self.last_signature.as_deref() == Some(&signature) {
            self.stalled_turns += 1;
        } else {
            self.last_signature = Some(signature);
            self.stalled_turns = 1;
        }
        self.stalled_turns >= self.max_stalled_turns
    }

    /// Reset all tracked state.
    pub fn reset(&mut self) {
        self.last_signature = None;
        self.stalled_turns = 0;
    }
}

fn turn_signature(tool_calls: &[ToolCall], observation_hint: &str) -> String {
    let mut parts = Vec::with_capacity(tool_calls.len() + 1);
    for call in tool_calls {
        let canonical_args = canonicalize_json(&call.arguments);
        let args_str = serde_json::to_string(&canonical_args).unwrap_or_default();
        parts.push(format!("{}:{}", call.name, args_str));
    }
    let hint = observation_hint.trim();
    parts.push(format!("obs:{hint}"));
    parts.join("|")
}

fn canonicalize_json(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<String, Value> = map
                .iter()
                .map(|(k, v)| (k.clone(), canonicalize_json(v)))
                .collect();
            let mut out = serde_json::Map::with_capacity(sorted.len());
            for (k, v) in sorted {
                out.insert(k, v);
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(canonicalize_json).collect()),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn call(name: &str, args: Value) -> ToolCall {
        ToolCall {
            id: "call_1".into(),
            name: name.into(),
            arguments: args,
        }
    }

    #[test]
    fn default_threshold_is_three() {
        let detector = NoProgressDetector::default();
        assert_eq!(detector.max_stalled_turns(), 3);
        assert_eq!(detector.stalled_turns(), 0);
    }

    #[test]
    fn three_identical_turns_trip_detector() {
        let mut detector = NoProgressDetector::default();
        let calls = vec![call("fs.read", json!({"path": "a.txt"}))];

        assert!(!detector.record_turn(&calls, "same content"));
        assert_eq!(detector.stalled_turns(), 1);

        assert!(!detector.record_turn(&calls, "same content"));
        assert_eq!(detector.stalled_turns(), 2);

        assert!(detector.record_turn(&calls, "same content"));
        assert_eq!(detector.stalled_turns(), 3);
    }

    #[test]
    fn differing_tool_call_or_observation_resets_streak() {
        let mut detector = NoProgressDetector::default();
        let calls_a = vec![call("fs.read", json!({"path": "a.txt"}))];
        let calls_b = vec![call("fs.read", json!({"path": "b.txt"}))];

        assert!(!detector.record_turn(&calls_a, "obs1"));
        assert!(!detector.record_turn(&calls_a, "obs1"));
        // Different tool call resets streak.
        assert!(!detector.record_turn(&calls_b, "obs1"));
        assert_eq!(detector.stalled_turns(), 1);

        // Same tool call with different observation resets streak.
        assert!(!detector.record_turn(&calls_b, "obs2"));
        assert_eq!(detector.stalled_turns(), 1);

        assert!(!detector.record_turn(&calls_b, "obs2"));
        assert!(detector.record_turn(&calls_b, "obs2"));
    }

    #[test]
    fn json_key_order_is_canonicalized() {
        let mut detector = NoProgressDetector::default();
        let calls_1 = vec![call("tool", json!({"a": 1, "b": 2}))];
        let calls_2 = vec![call("tool", json!({"b": 2, "a": 1}))];

        assert!(!detector.record_turn(&calls_1, "ok"));
        assert!(!detector.record_turn(&calls_2, "ok"));
        assert!(detector.record_turn(&calls_1, "ok"));
    }

    #[test]
    fn empty_no_progress_repeat_trips_and_reset_clears() {
        let mut detector = NoProgressDetector::default();
        assert!(!detector.record_turn(&[], ""));
        assert!(!detector.record_turn(&[], ""));
        assert!(detector.record_turn(&[], ""));

        detector.reset();
        assert_eq!(detector.stalled_turns(), 0);
        assert!(!detector.record_turn(&[], ""));
        assert_eq!(detector.stalled_turns(), 1);
    }
}
