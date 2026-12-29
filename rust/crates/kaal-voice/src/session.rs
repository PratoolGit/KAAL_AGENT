//! Voice session state machine for Live Talk: listening, thinking, speaking,
//! barge-in and hands-free looping.

use crate::vad::{Vad, VadConfig, VadEvent};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceState {
    Idle,
    Listening,
    Transcribing,
    Thinking,
    Speaking,
    Interrupted,
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceAction {
    None,
    StartCapture,
    StopCapture,
    SendToModel,
    ResumeListening,
}

#[derive(Debug, Clone)]
pub struct VoiceSessionConfig {
    pub wake_word: Option<String>,
    pub hands_free: bool,
    pub barge_in: bool,
    pub push_to_talk: bool,
}

impl Default for VoiceSessionConfig {
    fn default() -> Self {
        Self {
            wake_word: Some("kaal".into()),
            hands_free: false,
            barge_in: true,
            push_to_talk: true,
        }
    }
}

pub struct VoiceSession {
    state: VoiceState,
    config: VoiceSessionConfig,
    vad: Vad,
    last_transcript: String,
    muted: bool,
    turn_id: u64,
}

impl VoiceSession {
    pub fn new(config: VoiceSessionConfig, vad_config: VadConfig) -> Self {
        Self {
            state: VoiceState::Idle,
            config,
            vad: Vad::new(vad_config),
            last_transcript: String::new(),
            muted: false,
            turn_id: 0,
        }
    }

    pub fn state(&self) -> &VoiceState {
        &self.state
    }

    pub fn config(&self) -> &VoiceSessionConfig {
        &self.config
    }

    pub fn set_config(&mut self, config: VoiceSessionConfig) {
        self.config = config;
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    /// Enable or disable microphone mute. Muting stops active capture and
    /// suppresses listening activation and hands-free auto-resume.
    pub fn set_muted(&mut self, muted: bool) -> VoiceAction {
        self.muted = muted;
        if muted && matches!(self.state, VoiceState::Listening | VoiceState::Transcribing) {
            self.vad.reset();
            self.state = VoiceState::Idle;
            return VoiceAction::StopCapture;
        }
        VoiceAction::None
    }

    pub fn turn_id(&self) -> u64 {
        self.turn_id
    }

    pub fn start_listening(&mut self) -> VoiceAction {
        if self.muted || matches!(self.state, VoiceState::Speaking | VoiceState::Thinking) {
            return VoiceAction::None;
        }
        self.vad.reset();
        self.state = VoiceState::Listening;
        VoiceAction::StartCapture
    }

    pub fn push_to_talk_pressed(&mut self) -> VoiceAction {
        self.start_listening()
    }

    pub fn push_to_talk_released(&mut self) -> VoiceAction {
        if self.state == VoiceState::Listening {
            self.state = VoiceState::Transcribing;
            return VoiceAction::StopCapture;
        }
        VoiceAction::None
    }

    /// Feed one audio frame's RMS level. Returns capture actions driven by VAD.
    pub fn on_audio_level(&mut self, level: f32) -> VoiceAction {
        if self.muted {
            return VoiceAction::None;
        }
        if self.state != VoiceState::Listening {
            // Barge-in: loud speech while KAAL is talking interrupts playback
            // and invalidates the active turn.
            if self.state == VoiceState::Speaking && self.config.barge_in && level >= 0.05 {
                self.turn_id = self.turn_id.wrapping_add(1);
                self.state = VoiceState::Listening;
                self.vad.reset();
                return VoiceAction::StartCapture;
            }
            return VoiceAction::None;
        }
        match self.vad.process(level) {
            VadEvent::SpeechEnd => {
                if self.config.hands_free || !self.config.push_to_talk {
                    self.state = VoiceState::Transcribing;
                    return VoiceAction::StopCapture;
                }
                VoiceAction::None
            }
            _ => VoiceAction::None,
        }
    }

    /// Handle a final transcript. Returns the prompt to send to the model when
    /// the utterance should be acted on.
    pub fn on_transcript(&mut self, transcript: &str) -> Option<String> {
        let text = transcript.trim();
        if text.is_empty() {
            self.state = VoiceState::Idle;
            return None;
        }
        let command = match (&self.config.wake_word, self.config.hands_free) {
            (Some(word), true) => crate::wake::detect_wake_word(text, word),
            _ => Some(text.to_string()),
        };
        match command {
            Some(command) if !command.is_empty() => {
                self.turn_id = self.turn_id.wrapping_add(1);
                self.last_transcript = command.clone();
                self.state = VoiceState::Thinking;
                Some(command)
            }
            _ => {
                self.state = VoiceState::Idle;
                None
            }
        }
    }

    pub fn on_response_started(&mut self) {
        self.state = VoiceState::Speaking;
    }

    /// Start playback only if `turn_id` still matches the active turn.
    pub fn on_response_started_for_turn(&mut self, turn_id: u64) -> bool {
        if turn_id != self.turn_id {
            return false;
        }
        self.state = VoiceState::Speaking;
        true
    }

    pub fn on_speech_finished(&mut self) -> VoiceAction {
        self.vad.reset();
        if self.config.hands_free && !self.muted {
            self.state = VoiceState::Listening;
            VoiceAction::ResumeListening
        } else {
            self.state = VoiceState::Idle;
            VoiceAction::None
        }
    }

    /// Finish playback only if `turn_id` still matches the active turn.
    pub fn on_speech_finished_for_turn(&mut self, turn_id: u64) -> VoiceAction {
        if turn_id != self.turn_id {
            return VoiceAction::None;
        }
        self.on_speech_finished()
    }

    pub fn interrupt(&mut self) -> VoiceAction {
        self.turn_id = self.turn_id.wrapping_add(1);
        self.state = VoiceState::Interrupted;
        VoiceAction::StopCapture
    }

    pub fn fail(&mut self, message: impl Into<String>) {
        self.state = VoiceState::Error(message.into());
    }

    pub fn last_transcript(&self) -> &str {
        &self.last_transcript
    }

    pub fn state_label(&self) -> &'static str {
        match self.state {
            VoiceState::Idle => "idle",
            VoiceState::Listening => "listening",
            VoiceState::Transcribing => "transcribing",
            VoiceState::Thinking => "thinking",
            VoiceState::Speaking => "speaking",
            VoiceState::Interrupted => "interrupted",
            VoiceState::Error(_) => "error",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(hands_free: bool) -> VoiceSession {
        VoiceSession::new(
            VoiceSessionConfig {
                hands_free,
                ..Default::default()
            },
            VadConfig::default(),
        )
    }

    #[test]
    fn push_to_talk_cycle() {
        let mut session = session(false);
        assert_eq!(session.push_to_talk_pressed(), VoiceAction::StartCapture);
        assert_eq!(session.state(), &VoiceState::Listening);
        assert_eq!(session.push_to_talk_released(), VoiceAction::StopCapture);
        assert_eq!(session.state(), &VoiceState::Transcribing);
        let prompt = session.on_transcript("open the calendar").unwrap();
        assert_eq!(prompt, "open the calendar");
        assert_eq!(session.state(), &VoiceState::Thinking);
        session.on_response_started();
        assert_eq!(session.state(), &VoiceState::Speaking);
        assert_eq!(session.on_speech_finished(), VoiceAction::None);
        assert_eq!(session.state(), &VoiceState::Idle);
    }

    #[test]
    fn hands_free_requires_wake_word_and_loops() {
        let mut session = session(true);
        session.start_listening();
        assert!(session.on_transcript("just chatting").is_none());
        assert_eq!(session.state(), &VoiceState::Idle);
        session.start_listening();
        let prompt = session.on_transcript("KAAL what is the weather").unwrap();
        assert_eq!(prompt, "what is the weather");
        session.on_response_started();
        assert_eq!(session.on_speech_finished(), VoiceAction::ResumeListening);
        assert_eq!(session.state(), &VoiceState::Listening);
    }

    #[test]
    fn vad_end_of_speech_moves_to_transcription() {
        let mut session = session(true);
        session.start_listening();
        for _ in 0..40 {
            session.on_audio_level(0.2);
        }
        let mut action = VoiceAction::None;
        for _ in 0..40 {
            action = session.on_audio_level(0.0);
            if action == VoiceAction::StopCapture {
                break;
            }
        }
        assert_eq!(action, VoiceAction::StopCapture);
        assert_eq!(session.state(), &VoiceState::Transcribing);
    }

    #[test]
    fn barge_in_interrupts_speech() {
        let mut session = session(false);
        session.on_response_started();
        assert_eq!(session.state(), &VoiceState::Speaking);
        assert_eq!(session.on_audio_level(0.2), VoiceAction::StartCapture);
        assert_eq!(session.state(), &VoiceState::Listening);
    }

    #[test]
    fn errors_are_visible() {
        let mut session = session(false);
        session.fail("microphone unavailable");
        assert_eq!(session.state_label(), "error");
    }

    #[test]
    fn barge_in_invalidates_obsolete_turn_and_allows_steering() {
        let mut session = session(false);
        session.start_listening();
        assert_eq!(
            session.on_transcript("draft a report").as_deref(),
            Some("draft a report")
        );
        let turn_1 = session.turn_id();
        assert!(session.on_response_started_for_turn(turn_1));
        assert_eq!(session.state(), &VoiceState::Speaking);

        // User interrupts mid-sentence.
        assert_eq!(session.on_audio_level(0.2), VoiceAction::StartCapture);
        assert_eq!(session.state(), &VoiceState::Listening);
        assert_ne!(session.turn_id(), turn_1);

        // Late completion from the obsolete turn must not clobber Listening.
        assert_eq!(
            session.on_speech_finished_for_turn(turn_1),
            VoiceAction::None
        );
        assert_eq!(session.state(), &VoiceState::Listening);

        // Steering utterance starts a new turn.
        assert_eq!(
            session.on_transcript("keep it to three bullets").as_deref(),
            Some("keep it to three bullets")
        );
        let turn_2 = session.turn_id();
        assert_ne!(turn_2, turn_1);
        assert!(!session.on_response_started_for_turn(turn_1));
        assert_eq!(session.state(), &VoiceState::Thinking);
        assert!(session.on_response_started_for_turn(turn_2));
        assert_eq!(session.state(), &VoiceState::Speaking);
        assert_eq!(
            session.on_speech_finished_for_turn(turn_2),
            VoiceAction::None
        );
        assert_eq!(session.state(), &VoiceState::Idle);
    }

    #[test]
    fn barge_in_respects_config_and_threshold() {
        let mut disabled = VoiceSession::new(
            VoiceSessionConfig {
                barge_in: false,
                ..Default::default()
            },
            VadConfig::default(),
        );
        disabled.on_response_started();
        assert_eq!(disabled.on_audio_level(0.5), VoiceAction::None);
        assert_eq!(disabled.state(), &VoiceState::Speaking);

        let mut enabled = session(false);
        enabled.on_response_started();
        assert_eq!(enabled.on_audio_level(0.049), VoiceAction::None);
        assert_eq!(enabled.state(), &VoiceState::Speaking);
    }

    #[test]
    fn mute_suppresses_activation_barge_in_and_hands_free_resume() {
        let mut session = session(true);
        assert_eq!(session.set_muted(true), VoiceAction::None);
        assert!(session.is_muted());
        assert_eq!(session.start_listening(), VoiceAction::None);
        assert_eq!(session.push_to_talk_pressed(), VoiceAction::None);
        assert_eq!(session.state(), &VoiceState::Idle);

        // Mute stops an active capture once unmuted and started.
        assert_eq!(session.set_muted(false), VoiceAction::None);
        assert_eq!(session.start_listening(), VoiceAction::StartCapture);
        assert_eq!(session.set_muted(true), VoiceAction::StopCapture);
        assert_eq!(session.state(), &VoiceState::Idle);

        // While muted during playback, barge-in and hands-free auto-resume are suppressed.
        session.on_response_started();
        assert_eq!(session.on_audio_level(0.3), VoiceAction::None);
        assert_eq!(session.state(), &VoiceState::Speaking);
        assert_eq!(session.on_speech_finished(), VoiceAction::None);
        assert_eq!(session.state(), &VoiceState::Idle);
    }

    #[test]
    fn interrupt_stops_capture_and_invalidates_turn() {
        let mut session = session(true);
        session.start_listening();
        assert!(session.on_transcript("kaal run checks").is_some());
        let turn_id = session.turn_id();
        assert_eq!(session.interrupt(), VoiceAction::StopCapture);
        assert_eq!(session.state(), &VoiceState::Interrupted);
        assert_eq!(session.state_label(), "interrupted");
        assert_ne!(session.turn_id(), turn_id);
        assert!(!session.on_response_started_for_turn(turn_id));
        assert_eq!(session.state(), &VoiceState::Interrupted);
    }

    #[test]
    fn start_listening_blocked_while_speaking_or_thinking() {
        let mut session = session(false);
        session.start_listening();
        assert!(session.on_transcript("hello").is_some());
        assert_eq!(session.state(), &VoiceState::Thinking);
        assert_eq!(session.start_listening(), VoiceAction::None);
        assert_eq!(session.state(), &VoiceState::Thinking);

        session.on_response_started();
        assert_eq!(session.start_listening(), VoiceAction::None);
        assert_eq!(session.state(), &VoiceState::Speaking);
        assert_eq!(session.push_to_talk_released(), VoiceAction::None);
    }
}
