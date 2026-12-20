//! Voice and Live Talk: VAD, wake word, session state machine and cloud speech
//! providers. Browser speech recognition/synthesis runs in the webview and is
//! reported by the UI as its own provider.

pub mod providers;
pub mod session;
pub mod vad;
pub mod wake;

pub use providers::{
    AudioClip, AudioInput, OpenAiTts, OpenAiWhisper, PlaybackRequest, SpeechToText, TextToSpeech,
    Transcript, Voice,
};
pub use session::{VoiceAction, VoiceSession, VoiceSessionConfig, VoiceState};
pub use vad::{Vad, VadConfig, VadEvent, rms};
pub use wake::{detect_wake_word, should_activate};

/// Metadata shown in Settings → Voice.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceProviderInfo {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub requires_key: bool,
}

pub fn provider_catalog() -> Vec<VoiceProviderInfo> {
    vec![
        VoiceProviderInfo {
            id: "browser".into(),
            name: "System / browser speech".into(),
            kind: "stt+tts".into(),
            requires_key: false,
        },
        VoiceProviderInfo {
            id: "openai-whisper".into(),
            name: "OpenAI Whisper (STT)".into(),
            kind: "stt".into(),
            requires_key: true,
        },
        VoiceProviderInfo {
            id: "openai-tts".into(),
            name: "OpenAI speech (TTS)".into(),
            kind: "tts".into(),
            requires_key: true,
        },
    ]
}
