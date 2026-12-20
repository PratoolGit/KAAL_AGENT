//! Live Talk: continuous listen → transcribe → answer → speak loop.
//!
//! Audio capture and playback stay in the frontend (Web Audio); this crate owns
//! the state machine, VAD gating, barge-in and the provider calls.

use std::sync::Arc;

use async_trait::async_trait;
use kaal_core::{KaalError, Result};
use kaal_voice::providers::{AudioClip, AudioInput, SpeechToText, TextToSpeech};
use kaal_voice::vad::{Vad, VadConfig, VadEvent};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

/// Something the UI needs to render or play.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LiveEvent {
    Listening,
    SpeechStarted,
    SpeechEnded,
    Transcribing,
    Transcript { text: String },
    Thinking,
    Answer { text: String },
    Speaking { mime: String, audio_base64: String },
    Interrupted,
    Error { message: String },
}

/// Produces the assistant reply for a transcript.
#[async_trait]
pub trait Responder: Send + Sync {
    async fn respond(&self, transcript: &str) -> Result<String>;
}

pub struct LiveTalk {
    stt: Arc<dyn SpeechToText>,
    tts: Arc<dyn TextToSpeech>,
    responder: Arc<dyn Responder>,
    vad: Mutex<Vad>,
    buffer: Mutex<Vec<u8>>,
    sample_rate: u32,
    voice: Option<String>,
    rate: f32,
    events: Mutex<Option<mpsc::UnboundedSender<LiveEvent>>>,
    speaking: Arc<std::sync::atomic::AtomicBool>,
}

impl LiveTalk {
    pub fn new(
        stt: Arc<dyn SpeechToText>,
        tts: Arc<dyn TextToSpeech>,
        responder: Arc<dyn Responder>,
        sample_rate: u32,
    ) -> Arc<Self> {
        Arc::new(Self {
            stt,
            tts,
            responder,
            vad: Mutex::new(Vad::new(VadConfig::default())),
            buffer: Mutex::new(Vec::new()),
            sample_rate,
            voice: None,
            rate: 1.0,
            events: Mutex::new(None),
            speaking: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        })
    }

    pub fn with_voice(self: Arc<Self>, voice: Option<String>, rate: f32) -> Arc<Self> {
        Arc::new(Self {
            stt: self.stt.clone(),
            tts: self.tts.clone(),
            responder: self.responder.clone(),
            vad: Mutex::new(Vad::new(VadConfig::default())),
            buffer: Mutex::new(Vec::new()),
            sample_rate: self.sample_rate,
            voice,
            rate,
            events: Mutex::new(None),
            speaking: self.speaking.clone(),
        })
    }

    pub fn subscribe(&self) -> mpsc::UnboundedReceiver<LiveEvent> {
        let (tx, rx) = mpsc::unbounded_channel();
        *self.events.lock() = Some(tx);
        rx
    }

    fn emit(&self, event: LiveEvent) {
        if let Some(sender) = self.events.lock().as_ref() {
            let _ = sender.send(event);
        }
    }

    pub fn is_speaking(&self) -> bool {
        self.speaking.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Feed mono f32 samples from the microphone. Returns events emitted by the
    /// VAD for this frame so callers can update meters without a subscription.
    pub fn push_samples(&self, samples: &[f32]) -> VadEvent {
        let rms = if samples.is_empty() {
            0.0
        } else {
            (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
        };
        let event = self.vad.lock().process(rms);
        match event {
            VadEvent::SpeechStart => {
                self.emit(LiveEvent::SpeechStarted);
                self.buffer.lock().clear();
            }
            VadEvent::Speech | VadEvent::SpeechEnd => {}
            VadEvent::Silence => {}
        }
        if event != VadEvent::Silence {
            let mut buffer = self.buffer.lock();
            for sample in samples {
                buffer.extend_from_slice(&sample.to_le_bytes());
            }
            // Cap a single utterance at ~30 s of 16-bit mono audio.
            let cap = self.sample_rate as usize * 2 * 30;
            if buffer.len() > cap {
                let excess = buffer.len() - cap;
                buffer.drain(0..excess);
            }
        }
        event
    }

    /// Finish the current utterance: transcribe, answer, speak.
    pub async fn finish_utterance(&self) -> Result<Option<String>> {
        let pcm = std::mem::take(&mut *self.buffer.lock());
        // Anything under ~50 ms is a click, not speech.
        if pcm.len() < self.sample_rate as usize / 10 {
            return Ok(None);
        }
        self.emit(LiveEvent::SpeechEnded);
        self.emit(LiveEvent::Transcribing);
        let wav = wrap_wav(&pcm, self.sample_rate);
        let transcript = self
            .stt
            .transcribe(AudioInput {
                bytes: wav,
                mime: "audio/wav".into(),
                sample_rate: self.sample_rate,
            })
            .await?;
        let text = transcript.text.trim().to_string();
        if text.is_empty() {
            self.emit(LiveEvent::Listening);
            return Ok(None);
        }
        self.emit(LiveEvent::Transcript { text: text.clone() });
        self.emit(LiveEvent::Thinking);
        let answer = self.responder.respond(&text).await?;
        self.emit(LiveEvent::Answer {
            text: answer.clone(),
        });
        self.speak(&answer).await?;
        self.emit(LiveEvent::Listening);
        Ok(Some(text))
    }

    pub async fn speak(&self, text: &str) -> Result<AudioClip> {
        let clip = self
            .tts
            .synthesize(text, self.voice.as_deref(), self.rate)
            .await?;
        self.speaking
            .store(true, std::sync::atomic::Ordering::SeqCst);
        use base64::Engine;
        self.emit(LiveEvent::Speaking {
            mime: clip.mime.clone(),
            audio_base64: base64::engine::general_purpose::STANDARD.encode(&clip.bytes),
        });
        Ok(clip)
    }

    /// Called when the user starts talking over the assistant.
    pub fn interrupt(&self) {
        if self
            .speaking
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            self.emit(LiveEvent::Interrupted);
        }
    }

    pub fn playback_finished(&self) {
        self.speaking
            .store(false, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn notify_error(&self, error: &KaalError) {
        self.emit(LiveEvent::Error {
            message: error.to_string(),
        });
    }
}

/// Minimal 16-bit PCM WAV wrapper for STT providers.
pub fn wrap_wav(pcm_le: &[u8], sample_rate: u32) -> Vec<u8> {
    let data_len = pcm_le.len() as u32;
    let mut out = Vec::with_capacity(44 + pcm_le.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm_le);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kaal_voice::providers::{Transcript, Voice};

    struct FakeStt;
    #[async_trait]
    impl SpeechToText for FakeStt {
        fn name(&self) -> &str {
            "fake-stt"
        }
        async fn transcribe(&self, audio: AudioInput) -> Result<Transcript> {
            assert!(audio.bytes.starts_with(b"RIFF"));
            Ok(Transcript {
                text: "what is on my screen".into(),
                confidence: Some(0.9),
            })
        }
    }

    struct FakeTts;
    #[async_trait]
    impl TextToSpeech for FakeTts {
        fn name(&self) -> &str {
            "fake-tts"
        }
        async fn voices(&self) -> Result<Vec<Voice>> {
            Ok(vec![Voice {
                id: "v1".into(),
                name: "Voice".into(),
            }])
        }
        async fn synthesize(
            &self,
            text: &str,
            _voice: Option<&str>,
            _rate: f32,
        ) -> Result<AudioClip> {
            Ok(AudioClip {
                bytes: format!("audio:{text}").into_bytes(),
                mime: "audio/mpeg".into(),
            })
        }
    }

    struct EchoResponder;
    #[async_trait]
    impl Responder for EchoResponder {
        async fn respond(&self, transcript: &str) -> Result<String> {
            Ok(format!("You said: {transcript}"))
        }
    }

    fn talk() -> Arc<LiveTalk> {
        LiveTalk::new(
            Arc::new(FakeStt),
            Arc::new(FakeTts),
            Arc::new(EchoResponder),
            16_000,
        )
    }

    #[tokio::test]
    async fn full_turn_emits_events_in_order() {
        let talk = talk();
        let mut events = talk.subscribe();
        let loud = vec![0.5f32; 160];
        for _ in 0..10 {
            talk.push_samples(&loud);
        }
        let transcript = talk.finish_utterance().await.unwrap().unwrap();
        assert_eq!(transcript, "what is on my screen");
        let mut seen = Vec::new();
        while let Ok(event) = events.try_recv() {
            seen.push(event);
        }
        assert!(matches!(seen[0], LiveEvent::SpeechStarted));
        assert!(
            seen.iter()
                .any(|e| matches!(e, LiveEvent::Transcript { .. }))
        );
        assert!(seen.iter().any(|e| matches!(e, LiveEvent::Answer { .. })));
        assert!(seen.iter().any(|e| matches!(e, LiveEvent::Speaking { .. })));
        assert!(matches!(seen.last().unwrap(), LiveEvent::Listening));
        talk.playback_finished();
        assert!(!talk.is_speaking());
    }

    #[tokio::test]
    async fn silence_does_not_trigger_transcription() {
        let talk = talk();
        for _ in 0..10 {
            talk.push_samples(&[0.0f32; 160]);
        }
        assert!(talk.finish_utterance().await.unwrap().is_none());
    }

    #[tokio::test]
    async fn barge_in_reports_interruption() {
        let talk = talk();
        let mut events = talk.subscribe();
        talk.speak("hello").await.unwrap();
        assert!(talk.is_speaking());
        talk.interrupt();
        assert!(!talk.is_speaking());
        assert!(matches!(
            events.try_recv().unwrap(),
            LiveEvent::Speaking { .. }
        ));
        assert!(matches!(events.try_recv().unwrap(), LiveEvent::Interrupted));
        talk.interrupt();
        assert!(events.try_recv().is_err(), "second interrupt is a no-op");
    }

    #[test]
    fn wav_header_is_valid() {
        let wav = wrap_wav(&[0u8; 32], 16_000);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav.len(), 44 + 32);
    }
}
