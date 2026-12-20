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
}

impl VoiceSession {
    pub fn new(config: VoiceSessionConfig, vad_config: VadConfig) -> Self {
        Self {
            state: VoiceState::Idle,
            config,
            vad: Vad::new(vad_config),
            last_transcript: String::new(),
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

    pub fn start_listening(&mut self) -> VoiceAction {
        if matches!(self.state, VoiceState::Speaking | VoiceState::Thinking) {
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
        if self.state != VoiceState::Listening {
            // Barge-in: loud speech while KAAL is talking interrupts playback.
            if self.state == VoiceState::Speaking && self.config.barge_in && level >= 0.05 {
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

    pub fn on_speech_finished(&mut self) -> VoiceAction {
        self.vad.reset();
        if self.config.hands_free {
            self.state = VoiceState::Listening;
            VoiceAction::ResumeListening
        } else {
            self.state = VoiceState::Idle;
            VoiceAction::None
        }
    }

    pub fn interrupt(&mut self) -> VoiceAction {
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
}
