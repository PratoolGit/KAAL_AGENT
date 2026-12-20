//! Wake-word detection over transcripts. Deliberately simple and honest: the
//! wake word is matched in recognised text, not by an always-on keyword model.

/// Return the command after the wake word, or `None` when it is absent.
pub fn detect_wake_word(transcript: &str, wake_word: &str) -> Option<String> {
    let wake = wake_word.trim().to_lowercase();
    if wake.is_empty() {
        return None;
    }
    let normalized = transcript.to_lowercase();
    let mut search_from = 0usize;
    while let Some(found) = normalized[search_from..].find(&wake) {
        let start = search_from + found;
        let end = start + wake.len();
        let boundary_before = start == 0
            || !normalized[..start]
                .chars()
                .next_back()
                .map(|c| c.is_alphanumeric())
                .unwrap_or(false);
        let boundary_after = end == normalized.len()
            || !normalized[end..]
                .chars()
                .next()
                .map(|c| c.is_alphanumeric())
                .unwrap_or(false);
        if boundary_before && boundary_after {
            let remainder = transcript[end..]
                .trim()
                .trim_start_matches([' ', ',', '.', '!', '?']);
            return Some(remainder.to_string());
        }
        search_from = end;
    }
    None
}

/// Whether a transcript should start a turn in hands-free mode.
pub fn should_activate(transcript: &str, wake_word: Option<&str>, hands_free: bool) -> bool {
    match (wake_word, hands_free) {
        (Some(word), true) => detect_wake_word(transcript, word).is_some(),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_command_after_wake_word() {
        assert_eq!(
            detect_wake_word("Hey KAAL, what is on my screen?", "kaal").as_deref(),
            Some("what is on my screen?")
        );
        assert_eq!(
            detect_wake_word("Kaal open spotify", "KAAL").as_deref(),
            Some("open spotify")
        );
    }

    #[test]
    fn requires_word_boundaries() {
        assert!(detect_wake_word("kaalman is a name", "kaal").is_none());
        assert!(detect_wake_word("nothing here", "kaal").is_none());
    }

    #[test]
    fn hands_free_requires_wake_word() {
        assert!(!should_activate("open spotify", Some("kaal"), true));
        assert!(should_activate("kaal open spotify", Some("kaal"), true));
        assert!(should_activate("open spotify", Some("kaal"), false));
    }
}
