//! Cloud speech providers. Local/browser speech runs in the webview; these
//! providers are used when the user configures an OpenAI-compatible key.

use std::sync::Arc;

use async_trait::async_trait;
use kaal_core::{HttpRequest, HttpTransport, KaalError, Result};
use kaal_security::SecretString;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioInput {
    pub bytes: Vec<u8>,
    pub mime: String,
    pub sample_rate: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    pub text: String,
    pub confidence: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Voice {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioClip {
    pub bytes: Vec<u8>,
    pub mime: String,
}

#[async_trait]
pub trait SpeechToText: Send + Sync {
    fn name(&self) -> &str;
    async fn transcribe(&self, audio: AudioInput) -> Result<Transcript>;
}

#[async_trait]
pub trait TextToSpeech: Send + Sync {
    fn name(&self) -> &str;
    async fn voices(&self) -> Result<Vec<Voice>>;
    async fn synthesize(&self, text: &str, voice: Option<&str>, rate: f32) -> Result<AudioClip>;
}

/// OpenAI-compatible Whisper transcription.
pub struct OpenAiWhisper {
    transport: Arc<dyn HttpTransport>,
    base_url: String,
    api_key: SecretString,
    model: String,
}

impl OpenAiWhisper {
    pub fn new(
        transport: Arc<dyn HttpTransport>,
        base_url: impl Into<String>,
        api_key: SecretString,
        model: impl Into<String>,
    ) -> Self {
        Self {
            transport,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            api_key,
            model: model.into(),
        }
    }

    pub fn build_multipart(&self, audio: &AudioInput) -> (String, Vec<u8>) {
        let boundary = format!("----KAALBoundary{}", uuid::Uuid::new_v4().simple());
        let mut body = Vec::new();
        let mut field = |name: &str, value: &str| {
            body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
            body.extend_from_slice(
                format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                    .as_bytes(),
            );
        };
        field("model", &self.model);
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            b"Content-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n",
        );
        body.extend_from_slice(&audio.bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        (boundary, body)
    }
}

#[async_trait]
impl SpeechToText for OpenAiWhisper {
    fn name(&self) -> &str {
        "openai-whisper"
    }

    async fn transcribe(&self, audio: AudioInput) -> Result<Transcript> {
        if audio.bytes.is_empty() {
            return Err(KaalError::InvalidInput("no audio was captured".into()));
        }
        let (boundary, body) = self.build_multipart(&audio);
        let request = HttpRequest {
            method: "POST".into(),
            url: format!("{}/audio/transcriptions", self.base_url),
            headers: [
                (
                    "authorization".to_string(),
                    format!("Bearer {}", self.api_key.expose()),
                ),
                (
                    "content-type".to_string(),
                    format!("multipart/form-data; boundary={boundary}"),
                ),
            ]
            .into_iter()
            .collect(),
            body: Some(bytes::Bytes::from(body)),
            timeout: std::time::Duration::from_secs(90),
        };
        let response = self.transport.execute(request).await?;
        if !response.is_success() {
            return Err(kaal_ai::errors::normalize_http_error(
                response.status,
                &response.text(),
            ));
        }
        let value = response.json()?;
        let text = value
            .get("text")
            .and_then(|v| v.as_str())
            .ok_or_else(|| KaalError::Provider("transcription response had no text".into()))?;
        Ok(Transcript {
            text: text.trim().to_string(),
            confidence: None,
        })
    }
}

/// OpenAI-compatible speech synthesis.
pub struct OpenAiTts {
    transport: Arc<dyn HttpTransport>,
    base_url: String,
    api_key: SecretString,
    model: String,
}

impl OpenAiTts {
    pub fn new(
        transport: Arc<dyn HttpTransport>,
        base_url: impl Into<String>,
        api_key: SecretString,
        model: impl Into<String>,
    ) -> Self {
        Self {
            transport,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            api_key,
            model: model.into(),
        }
    }
}

#[async_trait]
impl TextToSpeech for OpenAiTts {
    fn name(&self) -> &str {
        "openai-tts"
    }

    async fn voices(&self) -> Result<Vec<Voice>> {
        Ok([
            "alloy", "ash", "coral", "echo", "fable", "nova", "onyx", "sage", "shimmer",
        ]
        .iter()
        .map(|id| Voice {
            id: (*id).to_string(),
            name: (*id).to_string(),
        })
        .collect())
    }

    async fn synthesize(&self, text: &str, voice: Option<&str>, rate: f32) -> Result<AudioClip> {
        if text.trim().is_empty() {
            return Err(KaalError::InvalidInput("nothing to speak".into()));
        }
        let body = serde_json::json!({
            "model": self.model,
            "input": text,
            "voice": voice.unwrap_or("alloy"),
            "speed": rate.clamp(0.5, 2.0),
        });
        let request = HttpRequest::post_json(format!("{}/audio/speech", self.base_url), body)
            .bearer(self.api_key.expose())
            .timeout(std::time::Duration::from_secs(90));
        let response = self.transport.execute(request).await?;
        if !response.is_success() {
            return Err(kaal_ai::errors::normalize_http_error(
                response.status,
                &response.text(),
            ));
        }
        let mime = response
            .headers
            .get("content-type")
            .cloned()
            .unwrap_or_else(|| "audio/mpeg".to_string());
        Ok(AudioClip {
            bytes: response.body.to_vec(),
            mime,
        })
    }
}

/// Barge-in-friendly playback description handed to the webview.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackRequest {
    pub audio_base64: String,
    pub mime: String,
    pub interruptible: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use kaal_ai::testing::{MockResponse, MockTransport};

    #[tokio::test]
    async fn whisper_parses_transcript() {
        let transport = MockTransport::new(vec![MockResponse::json(
            serde_json::json!({"text": "  hello world  "}),
        )]);
        let stt = OpenAiWhisper::new(
            transport.clone(),
            "https://api.openai.com/v1",
            SecretString::new("sk-test"),
            "whisper-1",
        );
        let transcript = stt
            .transcribe(AudioInput {
                bytes: vec![1, 2, 3],
                mime: "audio/wav".into(),
                sample_rate: 16_000,
            })
            .await
            .unwrap();
        assert_eq!(transcript.text, "hello world");
        let request = transport.last_request().unwrap();
        assert_eq!(
            request.url,
            "https://api.openai.com/v1/audio/transcriptions"
        );
        let content_type = request.headers.get("content-type").unwrap();
        assert!(content_type.starts_with("multipart/form-data; boundary="));
    }

    #[tokio::test]
    async fn whisper_rejects_empty_audio() {
        let stt = OpenAiWhisper::new(
            MockTransport::new(vec![]),
            "https://api.openai.com/v1",
            SecretString::new("k"),
            "whisper-1",
        );
        let error = stt
            .transcribe(AudioInput {
                bytes: vec![],
                mime: "audio/wav".into(),
                sample_rate: 16_000,
            })
            .await
            .unwrap_err();
        assert!(matches!(error, KaalError::InvalidInput(_)));
    }

    #[tokio::test]
    async fn tts_sends_request_and_returns_audio() {
        let transport = MockTransport::new(vec![MockResponse::raw(200, "AUDIO")]);
        let tts = OpenAiTts::new(
            transport.clone(),
            "https://api.openai.com/v1",
            SecretString::new("sk-test"),
            "gpt-4o-mini-tts",
        );
        let clip = tts.synthesize("hello", Some("nova"), 1.2).await.unwrap();
        assert_eq!(clip.bytes, b"AUDIO");
        let body = transport.last_body().unwrap();
        assert_eq!(body["voice"], "nova");
        assert_eq!(body["input"], "hello");
        assert!(tts.voices().await.unwrap().iter().any(|v| v.id == "nova"));
    }
}
