//! Voice and Live Talk: VAD, wake word, session state machine and cloud speech
//! providers. Browser speech recognition/synthesis runs in the webview and is
//! reported by the UI as its own provider.

pub mod local;
pub mod local_tts;
pub mod providers;
pub mod session;
pub mod vad;
pub mod wake;

pub use local::{LocalWhisper, LocalWhisperStatus};
pub use local_tts::LocalTtsStatus;
pub use providers::{
    AudioClip, AudioInput, OpenAiTts, OpenAiWhisper, PlaybackRequest, SpeechToText, TextToSpeech,
    Transcript, Voice,
};
pub use session::{VoiceAction, VoiceSession, VoiceSessionConfig, VoiceState};
pub use vad::{Vad, VadConfig, VadEvent, rms};
pub use wake::{detect_wake_word, should_activate};

/// One speech provider and whether this machine can actually use it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceProviderInfo {
    pub id: String,
    pub name: String,
    /// `stt`, `tts` or `stt+tts`.
    pub kind: String,
    pub requires_key: bool,
    /// True only when the provider can run right now.
    pub available: bool,
    /// `local`, `system`, `cloud` or `browser`.
    pub origin: String,
    pub detail: String,
}

impl VoiceProviderInfo {
    fn new(
        id: &str,
        name: &str,
        kind: &str,
        requires_key: bool,
        available: bool,
        origin: &str,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind: kind.into(),
            requires_key,
            available,
            origin: origin.into(),
            detail: detail.into(),
        }
    }
}

/// Everything the UI needs to render the voice screen honestly.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceCapabilities {
    pub providers: Vec<VoiceProviderInfo>,
    /// True when at least one recognizer can run without any API key.
    pub free_stt: bool,
    /// True when the installed Windows voices can speak.
    pub free_tts: bool,
    pub local: LocalWhisperStatus,
    pub stt_provider: String,
    pub tts_provider: String,
    /// Explanation shown when nothing can listen.
    pub note: String,
}

/// Inputs for [`capabilities`]. `openai_key` is whether a usable
/// OpenAI-compatible key is stored; the `system_*` flags are reported by the
/// webview, which is the only place that can see installed voices and its own
/// recognizer.
#[derive(Debug, Clone, Copy)]
pub struct Probe<'a> {
    pub data_dir: &'a std::path::Path,
    pub stt_provider: &'a str,
    pub tts_provider: &'a str,
    pub local_binary: Option<&'a str>,
    pub local_model: Option<&'a str>,
    pub openai_key: bool,
    pub system_tts: Option<bool>,
    pub system_stt: Option<bool>,
}

/// Probe the machine and describe what voice can do.
pub fn capabilities(probe: Probe<'_>) -> VoiceCapabilities {
    let Probe {
        data_dir,
        stt_provider,
        tts_provider,
        local_binary,
        local_model,
        openai_key,
        system_tts,
        system_stt,
    } = probe;
    let local = LocalWhisper::discover(data_dir, local_binary, local_model);
    let system_tts = system_tts.unwrap_or(false);
    let system_stt = system_stt.unwrap_or(false);

    let mut providers = vec![
        VoiceProviderInfo::new(
            "browser",
            "System voices (Windows)",
            "tts",
            false,
            system_tts,
            "system",
            if system_tts {
                "Speaks with the voices installed in Windows. No key, no network."
            } else {
                "This webview does not expose speech synthesis."
            },
        ),
        VoiceProviderInfo::new(
            "browser-stt",
            "System recognizer",
            "stt",
            false,
            system_stt,
            "browser",
            if system_stt {
                "Uses the webview speech recognizer."
            } else {
                "The bundled WebView2 does not ship a speech recognizer; use the local \
                 whisper.cpp provider or a cloud key."
            },
        ),
        VoiceProviderInfo::new(
            "local-whisper",
            "Local Whisper (whisper.cpp)",
            "stt",
            false,
            local.available,
            "local",
            local.detail.clone(),
        ),
        VoiceProviderInfo::new(
            "openai-whisper",
            "OpenAI Whisper",
            "stt",
            true,
            openai_key,
            "cloud",
            if openai_key {
                "Transcribes through your OpenAI provider."
            } else {
                "Needs an OpenAI provider key in Settings → Providers."
            },
        ),
        VoiceProviderInfo::new(
            "openai-tts",
            "OpenAI speech",
            "tts",
            true,
            openai_key,
            "cloud",
            if openai_key {
                "High quality cloud voices, billed per character."
            } else {
                "Needs an OpenAI provider key in Settings → Providers."
            },
        ),
    ];
    providers.sort_by_key(|provider| !provider.available);

    let free_stt = system_stt || local.available;
    let free_tts = system_tts;
    let note = if !free_stt && !openai_key {
        "No speech recognizer is available yet. Install whisper.cpp, or add an OpenAI key, \
         or type your message instead."
            .to_string()
    } else if !free_tts && !openai_key {
        "KAAL can hear you but has no voice to answer with. Install Windows speech voices or \
         add an OpenAI key."
            .to_string()
    } else {
        String::new()
    };

    VoiceCapabilities {
        providers,
        free_stt,
        free_tts,
        local,
        stt_provider: stt_provider.to_string(),
        tts_provider: tts_provider.to_string(),
        note,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A minimal 16-bit mono WAV so provider tests can exercise real decoding.
    pub fn tiny_wav() -> Vec<u8> {
        let samples: [i16; 160] = [0; 160];
        let mut pcm = Vec::new();
        for sample in samples {
            pcm.extend_from_slice(&sample.to_le_bytes());
        }
        kaal_realtime_wav(&pcm, 16_000)
    }

    fn kaal_realtime_wav(pcm: &[u8], sample_rate: u32) -> Vec<u8> {
        let data_len = pcm.len() as u32;
        let mut out = Vec::with_capacity(44 + pcm.len());
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_len).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        out.extend_from_slice(pcm);
        out
    }

    #[test]
    fn capabilities_never_claim_an_unavailable_provider() {
        let dir = tempfile::tempdir().unwrap();
        let caps = capabilities(Probe {
            data_dir: dir.path(),
            stt_provider: "browser",
            tts_provider: "browser",
            local_binary: None,
            local_model: None,
            openai_key: false,
            system_tts: None,
            system_stt: None,
        });
        assert!(!caps.free_stt);
        assert!(!caps.free_tts);
        assert!(caps.providers.iter().all(|p| !p.available));
        assert!(caps.note.contains("No speech recognizer"));
    }

    #[test]
    fn system_voices_are_reported_as_free_tts() {
        let dir = tempfile::tempdir().unwrap();
        let caps = capabilities(Probe {
            data_dir: dir.path(),
            stt_provider: "browser",
            tts_provider: "browser",
            local_binary: None,
            local_model: None,
            openai_key: false,
            system_tts: Some(true),
            system_stt: None,
        });
        assert!(caps.free_tts);
        assert!(!caps.free_stt);
        assert!(
            caps.providers
                .iter()
                .any(|p| p.id == "browser" && p.available && !p.requires_key)
        );
    }

    #[test]
    fn an_openai_key_enables_the_cloud_providers() {
        let dir = tempfile::tempdir().unwrap();
        let caps = capabilities(Probe {
            data_dir: dir.path(),
            stt_provider: "openai-whisper",
            tts_provider: "openai-tts",
            local_binary: None,
            local_model: None,
            openai_key: true,
            system_tts: None,
            system_stt: None,
        });
        assert!(
            caps.providers
                .iter()
                .any(|p| p.id == "openai-whisper" && p.available)
        );
        assert!(
            caps.providers
                .iter()
                .any(|p| p.id == "openai-tts" && p.available)
        );
        assert!(caps.note.is_empty());
    }

    #[test]
    fn wav_fixture_is_valid() {
        let wav = tiny_wav();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert!(wav.len() > 44);
    }
}
