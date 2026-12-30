//! Deterministic, zero-LLM System 1 intent router and command grammar.
//!
//! Fast-paths unambiguous, low-risk local control commands (stop, pause,
//! resume, takeover, app launch, scroll, media controls, screenshot, window
//! listing) without touching a model or the network. Anything ambiguous,
//! multi-step, consequential, or unrecognized escalates to System 2.

use serde::{Deserialize, Serialize};

/// Scroll direction for fast local scrolling commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrollDirection {
    Up,
    Down,
    Left,
    Right,
}

/// Media control actions handled by the System 1 fast path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaAction {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Mute,
    Unmute,
    VolumeUp,
    VolumeDown,
}

/// Unambiguous, low-risk intents eligible for deterministic execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FastIntent {
    Stop,
    Pause,
    Resume,
    TakeOver,
    OpenApp {
        target: String,
    },
    Scroll {
        direction: ScrollDirection,
        amount: u32,
    },
    MediaControl {
        action: MediaAction,
    },
    Screenshot,
    ListWindows,
}

/// Routing verdict returned by the System 1 intent router.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "route", rename_all = "snake_case")]
pub enum RouteDecision {
    Fast {
        intent: FastIntent,
        confidence: f32,
        reason: String,
    },
    Escalate {
        reason: String,
    },
}

const DEFAULT_SCROLL_AMOUNT: u32 = 3;

const CONSEQUENTIAL_KEYWORDS: &[&str] = &[
    "delete",
    "remove",
    "send",
    "email",
    "buy",
    "purchase",
    "pay",
    "transfer",
    "publish",
    "submit",
    "install",
    "uninstall",
    "format",
    "rm",
];

const MULTI_STEP_CONNECTORS: &[&str] = &["and then", "after that", "then ", ";"];

const COMMA_VERBS: &[&str] = &[
    "open", "launch", "start", "close", "click", "type", "write", "read", "scroll", "take", "list",
    "show", "search", "find", "play", "pause", "stop", "mute", "resume", "continue", "run",
    "check", "copy", "paste", "save", "move", "rename", "create", "edit", "update", "delete",
    "remove", "send",
];

/// Route a raw user utterance through the deterministic System 1 grammar.
pub fn route_command(input: &str) -> RouteDecision {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return escalate("empty command");
    }

    let normalized = normalize(trimmed);

    // 1. Consequential actions must always go through System 2 + policy checks.
    if let Some(keyword) = find_consequential_keyword(&normalized) {
        return escalate(format!("contains consequential keyword `{keyword}`"));
    }

    // 2. Multi-step instructions require System 2 planning.
    if let Some(connector) = find_multi_step_connector(&normalized) {
        return escalate(format!("multi-step command detected (`{connector}`)"));
    }

    // 3. Questions and explicit uncertainty escalate to System 2.
    if trimmed.contains('?') {
        return escalate("question requires System 2 reasoning");
    }
    if has_word(&normalized, "maybe")
        || has_word(&normalized, "perhaps")
        || has_word(&normalized, "possibly")
    {
        return escalate("ambiguous command");
    }

    // 4. Exact immediate control commands.
    match normalized.as_str() {
        "stop" | "cancel" | "halt" | "abort" => {
            return fast(FastIntent::Stop, 0.99, "immediate stop command");
        }
        "pause" => {
            return fast(FastIntent::Pause, 0.98, "immediate pause command");
        }
        "resume" | "continue" => {
            return fast(FastIntent::Resume, 0.98, "immediate resume command");
        }
        "take over" | "takeover" => {
            return fast(FastIntent::TakeOver, 0.99, "user takeover command");
        }
        "screenshot" | "take screenshot" | "take a screenshot" | "capture screen" => {
            return fast(FastIntent::Screenshot, 0.97, "screenshot command");
        }
        "list windows" | "show windows" | "open windows" => {
            return fast(FastIntent::ListWindows, 0.96, "list windows command");
        }
        _ => {}
    }

    // 5. Media control commands.
    if let Some(action) = parse_media_action(&normalized) {
        return fast(
            FastIntent::MediaControl { action },
            0.95,
            "media control command",
        );
    }

    // 6. Scroll commands.
    if let Some((direction, amount)) = parse_scroll(&normalized) {
        return fast(
            FastIntent::Scroll { direction, amount },
            0.94,
            "scroll command",
        );
    }

    // 7. Open / launch application commands.
    if let Some(target) = parse_open_app(&normalized) {
        if target.is_empty() {
            return escalate("missing application target");
        }
        return fast(
            FastIntent::OpenApp { target },
            0.92,
            "application launch command",
        );
    }

    escalate("unrecognized command; escalating to System 2")
}

/// Decide whether the agent loop should escalate from fast execution to
/// deeper System 2 reasoning based on runtime feedback.
pub fn should_escalate(
    previous_verification_failed: bool,
    unexpected_dialog: bool,
    step_count: usize,
) -> Option<&'static str> {
    if unexpected_dialog {
        return Some("unexpected dialog requires System 2 reasoning");
    }
    if previous_verification_failed {
        return Some("previous verification failed; escalating to System 2");
    }
    if step_count >= 10 {
        return Some("high step count requires System 2 replanning");
    }
    None
}

fn fast(intent: FastIntent, confidence: f32, reason: impl Into<String>) -> RouteDecision {
    RouteDecision::Fast {
        intent,
        confidence,
        reason: reason.into(),
    }
}

fn escalate(reason: impl Into<String>) -> RouteDecision {
    RouteDecision::Escalate {
        reason: reason.into(),
    }
}

/// Lowercase, collapse whitespace, and strip trailing punctuation (except `?`).
fn normalize(input: &str) -> String {
    let trimmed = input.trim().trim_end_matches(['.', '!', ' ', '\t', '\n']);
    let mut out = String::with_capacity(trimmed.len());
    let mut last_space = false;
    for ch in trimmed.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(lower);
            last_space = false;
        }
    }
    out.trim().to_string()
}

fn has_word(haystack: &str, needle: &str) -> bool {
    haystack
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .any(|token| token == needle)
}

fn find_consequential_keyword(normalized: &str) -> Option<&'static str> {
    CONSEQUENTIAL_KEYWORDS
        .iter()
        .copied()
        .find(|kw| has_word(normalized, kw))
}

fn find_multi_step_connector(normalized: &str) -> Option<&'static str> {
    for connector in MULTI_STEP_CONNECTORS {
        if normalized.contains(connector) {
            return Some(connector.trim());
        }
    }
    // Detect comma-separated verb clauses (e.g., "open notepad, write hello").
    if let Some((_, after)) = normalized.split_once(',') {
        let after = after.trim();
        if let Some(first_word) = after.split_whitespace().next() {
            let clean = first_word.trim_matches(|c: char| !c.is_alphanumeric());
            if COMMA_VERBS.contains(&clean) {
                return Some(",");
            }
        }
    }
    None
}

fn parse_media_action(normalized: &str) -> Option<MediaAction> {
    match normalized {
        "mute" | "mute audio" | "mute sound" | "mute volume" => Some(MediaAction::Mute),
        "unmute" | "unmute audio" | "unmute sound" | "unmute volume" => Some(MediaAction::Unmute),
        "play" | "play music" | "play audio" => Some(MediaAction::Play),
        "pause music" | "pause audio" | "pause media" => Some(MediaAction::Pause),
        "toggle playback" | "play pause" | "play/pause" => Some(MediaAction::Toggle),
        "next" | "next track" | "next song" | "skip" | "skip track" => Some(MediaAction::Next),
        "previous" | "previous track" | "previous song" | "prev track" | "prev song" => {
            Some(MediaAction::Previous)
        }
        "volume up" | "turn volume up" | "louder" => Some(MediaAction::VolumeUp),
        "volume down" | "turn volume down" | "quieter" | "softer" => Some(MediaAction::VolumeDown),
        _ => None,
    }
}

fn parse_scroll(normalized: &str) -> Option<(ScrollDirection, u32)> {
    let rest = normalized.strip_prefix("scroll ")?;
    let mut parts = rest.split_whitespace();
    let dir = match parts.next()? {
        "up" => ScrollDirection::Up,
        "down" => ScrollDirection::Down,
        "left" => ScrollDirection::Left,
        "right" => ScrollDirection::Right,
        _ => return None,
    };

    let amount = match parts.next() {
        None => DEFAULT_SCROLL_AMOUNT,
        Some(raw) => {
            let parsed = raw.parse::<u32>().ok()?;
            if parsed == 0 {
                return None;
            }
            // Reject unexpected trailing words other than "lines"/"steps"/"times".
            if let Some(unit) = parts.next() {
                if !matches!(unit, "line" | "lines" | "step" | "steps" | "time" | "times")
                    || parts.next().is_some()
                {
                    return None;
                }
            }
            parsed
        }
    };
    Some((dir, amount))
}

fn parse_open_app(normalized: &str) -> Option<String> {
    let rest = normalized
        .strip_prefix("open ")
        .or_else(|| normalized.strip_prefix("launch "))?;
    let rest = rest.strip_prefix("the ").unwrap_or(rest).trim();
    // Avoid matching overly complex phrases that look like free-form tasks.
    if rest.is_empty() || rest.split_whitespace().count() > 3 {
        return None;
    }
    if rest.contains(" and ") || rest.contains(" with ") || rest.contains(" to ") {
        return None;
    }
    Some(rest.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_fast(input: &str, expected: FastIntent) {
        match route_command(input) {
            RouteDecision::Fast {
                intent,
                confidence,
                reason,
            } => {
                assert_eq!(intent, expected, "input: {input:?}");
                assert!(
                    (0.5..=1.0).contains(&confidence),
                    "confidence out of range for {input:?}: {confidence}"
                );
                assert!(!reason.is_empty(), "empty reason for {input:?}");
            }
            RouteDecision::Escalate { reason } => {
                panic!("expected Fast({expected:?}) for {input:?}, got Escalate({reason:?})");
            }
        }
    }

    fn assert_escalate(input: &str) {
        match route_command(input) {
            RouteDecision::Escalate { reason } => {
                assert!(!reason.is_empty(), "empty escalate reason for {input:?}");
            }
            RouteDecision::Fast { intent, .. } => {
                panic!("expected Escalate for {input:?}, got Fast({intent:?})");
            }
        }
    }

    #[test]
    fn immediate_control_intents() {
        assert_fast("stop", FastIntent::Stop);
        assert_fast("Cancel!", FastIntent::Stop);
        assert_fast("  HALT. ", FastIntent::Stop);
        assert_fast("pause", FastIntent::Pause);
        assert_fast("resume", FastIntent::Resume);
        assert_fast("continue", FastIntent::Resume);
        assert_fast("take over", FastIntent::TakeOver);
        assert_fast("takeover", FastIntent::TakeOver);
    }

    #[test]
    fn app_scroll_screenshot_windows_intents() {
        assert_fast(
            "open calculator",
            FastIntent::OpenApp {
                target: "calculator".into(),
            },
        );
        assert_fast(
            "Launch Notepad",
            FastIntent::OpenApp {
                target: "notepad".into(),
            },
        );
        assert_fast(
            "scroll down",
            FastIntent::Scroll {
                direction: ScrollDirection::Down,
                amount: DEFAULT_SCROLL_AMOUNT,
            },
        );
        assert_fast(
            "scroll up",
            FastIntent::Scroll {
                direction: ScrollDirection::Up,
                amount: DEFAULT_SCROLL_AMOUNT,
            },
        );
        assert_fast(
            "scroll down 5 lines",
            FastIntent::Scroll {
                direction: ScrollDirection::Down,
                amount: 5,
            },
        );
        assert_fast("take a screenshot", FastIntent::Screenshot);
        assert_fast("list windows", FastIntent::ListWindows);
    }

    #[test]
    fn media_control_intents() {
        assert_fast(
            "mute",
            FastIntent::MediaControl {
                action: MediaAction::Mute,
            },
        );
        assert_fast(
            "play",
            FastIntent::MediaControl {
                action: MediaAction::Play,
            },
        );
        assert_fast(
            "pause music",
            FastIntent::MediaControl {
                action: MediaAction::Pause,
            },
        );
        assert_fast(
            "next track",
            FastIntent::MediaControl {
                action: MediaAction::Next,
            },
        );
        assert_fast(
            "volume up",
            FastIntent::MediaControl {
                action: MediaAction::VolumeUp,
            },
        );
        assert_fast(
            "volume down",
            FastIntent::MediaControl {
                action: MediaAction::VolumeDown,
            },
        );
    }

    #[test]
    fn escalates_on_consequential_keywords() {
        for kw in [
            "delete",
            "remove",
            "send",
            "email",
            "buy",
            "purchase",
            "pay",
            "transfer",
            "publish",
            "submit",
            "install",
            "uninstall",
            "format",
            "rm",
        ] {
            assert_escalate(&format!("{kw} something"));
        }
        // Consequential word combined with an otherwise-fast prefix.
        assert_escalate("open terminal and rm temp");
        assert_escalate("open mail to send report");
    }

    #[test]
    fn consequential_keyword_uses_word_boundaries() {
        // "terminal" contains "rm" as a substring, not a word.
        assert_fast(
            "open terminal",
            FastIntent::OpenApp {
                target: "terminal".into(),
            },
        );
    }

    #[test]
    fn escalates_on_multi_step_ambiguity_and_unknown() {
        assert_escalate("");
        assert_escalate("   ");
        assert_escalate("open calculator and then close it");
        assert_escalate("scroll down after that take a screenshot");
        assert_escalate("open notepad; list windows");
        assert_escalate("open notepad, scroll down");
        assert_escalate("can you open calculator?");
        assert_escalate("maybe open notepad");
        assert_escalate("summarize my project architecture");
    }

    #[test]
    fn should_escalate_runtime_conditions() {
        assert_eq!(should_escalate(false, false, 0), None);
        assert_eq!(should_escalate(false, false, 5), None);
        assert!(should_escalate(true, false, 1).is_some());
        assert!(should_escalate(false, true, 1).is_some());
        assert!(should_escalate(false, false, 10).is_some());
    }
}
