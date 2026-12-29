//! Local speech recognition through a `whisper.cpp` binary.
//!
//! KAAL does not ship a model: the binary and the model file are detected from
//! the settings, the data directory or `PATH`, and the UI reports exactly what
//! was found. When nothing is installed this provider is simply unavailable and
//! the honest reason is surfaced to the user.

use std::path::{Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use kaal_core::{KaalError, Result};
use serde::{Deserialize, Serialize};
use tokio::process::Command;

use crate::providers::{AudioInput, SpeechToText, Transcript};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Result of probing the machine for a usable local transcriber.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalWhisperStatus {
    pub available: bool,
    pub binary: Option<String>,
    pub model: Option<String>,
    /// Human-readable explanation, shown verbatim in Settings → Voice.
    pub detail: String,
}

impl LocalWhisperStatus {
    fn missing(detail: impl Into<String>) -> Self {
        Self {
            available: false,
            binary: None,
            model: None,
            detail: detail.into(),
        }
    }
}

const BINARY_NAMES: [&str; 4] = ["whisper-cli", "whisper-cpp", "main", "whisper"];

pub struct LocalWhisper {
    binary: PathBuf,
    model: PathBuf,
    language: Option<String>,
    timeout: Duration,
}

impl LocalWhisper {
    pub fn new(binary: impl Into<PathBuf>, model: impl Into<PathBuf>) -> Self {
        Self {
            binary: binary.into(),
            model: model.into(),
            language: None,
            timeout: Duration::from_secs(180),
        }
    }

    pub fn with_language(mut self, language: Option<String>) -> Self {
        self.language = language.filter(|value| !value.trim().is_empty());
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Probe the machine: explicit paths win, then the data directory, then `PATH`.
    pub fn discover(
        data_dir: &Path,
        binary: Option<&str>,
        model: Option<&str>,
    ) -> LocalWhisperStatus {
        let binary = match binary.map(str::trim).filter(|value| !value.is_empty()) {
            Some(path) => {
                let path = PathBuf::from(path);
                if is_executable(&path) {
                    Some(path)
                } else {
                    return LocalWhisperStatus::missing(format!(
                        "The configured whisper.cpp binary `{}` does not exist or is not executable.",
                        path.display()
                    ));
                }
            }
            None => find_binary(data_dir),
        };
        let model = match model.map(str::trim).filter(|value| !value.is_empty()) {
            Some(path) => {
                let path = PathBuf::from(path);
                if path.is_file() {
                    Some(path)
                } else {
                    return LocalWhisperStatus::missing(format!(
                        "The configured Whisper model `{}` was not found.",
                        path.display()
                    ));
                }
            }
            None => find_model(data_dir),
        };
        match (binary, model) {
            (Some(binary), Some(model)) => LocalWhisperStatus {
                available: true,
                binary: Some(binary.display().to_string()),
                model: Some(model.display().to_string()),
                detail: format!(
                    "Local transcription ready with {}.",
                    model
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_else(|| "the detected model".into())
                ),
            },
            (Some(_), None) => LocalWhisperStatus::missing(format!(
                "whisper.cpp was found but no model file is present. Put a `ggml-*.bin` model in {}.",
                models_dir(data_dir).display()
            )),
            (None, Some(_)) => LocalWhisperStatus::missing(
                "A Whisper model is present but no whisper.cpp binary was found. Install \
                 whisper.cpp or set its path in Settings → Voice.",
            ),
            (None, None) => LocalWhisperStatus::missing(
                "Local transcription is optional. Install whisper.cpp and download a model to \
                 transcribe offline, or use the system recognizer or a cloud provider.",
            ),
        }
    }

    /// Build a transcriber from the persisted preferences.
    pub fn from_preferences(
        data_dir: &Path,
        binary: Option<&str>,
        model: Option<&str>,
    ) -> Result<Self> {
        let status = Self::discover(data_dir, binary, model);
        match (status.binary, status.model) {
            (Some(binary), Some(model)) => Ok(Self::new(binary, model)),
            _ => Err(KaalError::Config(status.detail)),
        }
    }

    async fn run(&self, audio: &AudioInput) -> Result<String> {
        if audio.bytes.is_empty() {
            return Err(KaalError::InvalidInput("no audio was captured".into()));
        }
        if !audio.mime.contains("wav") {
            return Err(KaalError::InvalidInput(
                "local transcription needs 16 kHz mono WAV audio".into(),
            ));
        }
        let workdir = tempfile::Builder::new()
            .prefix("kaal-whisper-")
            .tempdir()
            .map_err(|error| KaalError::Internal(format!("cannot create temp dir: {error}")))?;
        let wav = workdir.path().join("input.wav");
        tokio::fs::write(&wav, &audio.bytes)
            .await
            .map_err(|error| KaalError::Internal(format!("cannot write audio: {error}")))?;
        let out = workdir.path().join("transcript");

        let mut command = Command::new(&self.binary);
        command
            .arg("-m")
            .arg(&self.model)
            .arg("-f")
            .arg(&wav)
            .arg("-otxt")
            .arg("-of")
            .arg(&out)
            .arg("-np");
        if let Some(language) = &self.language {
            command.arg("-l").arg(language);
        }
        #[cfg(windows)]
        command.creation_flags(CREATE_NO_WINDOW);
        command.kill_on_drop(true);
        let child = command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output();

        let output = match tokio::time::timeout(self.timeout, child).await {
            Err(_) => {
                return Err(KaalError::Provider(format!(
                    "local transcription timed out after {}s",
                    self.timeout.as_secs()
                )));
            }
            Ok(Err(error)) => {
                return Err(KaalError::Provider(format!(
                    "cannot run {}: {error}",
                    self.binary.display()
                )));
            }
            Ok(Ok(output)) => output,
        };

        let text_file = out.with_extension("txt");
        let text = match tokio::fs::read_to_string(&text_file).await {
            Ok(text) => text,
            Err(_) if output.status.success() => {
                // Older builds print the transcript to stdout instead.
                String::from_utf8_lossy(&output.stdout).to_string()
            }
            Err(_) => String::new(),
        };
        if !output.status.success() && text.trim().is_empty() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = stderr
                .lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("whisper.cpp exited with an error")
                .trim()
                .to_string();
            return Err(KaalError::Provider(format!(
                "local transcription failed: {detail}"
            )));
        }
        Ok(strip_timestamps(&text))
    }
}

#[async_trait]
impl SpeechToText for LocalWhisper {
    fn name(&self) -> &str {
        "local-whisper"
    }

    async fn transcribe(&self, audio: AudioInput) -> Result<Transcript> {
        let text = self.run(&audio).await?;
        Ok(Transcript {
            text,
            confidence: None,
        })
    }
}

/// `-otxt` writes plain text, but some builds emit `[00:00:00.000 --> ...]  words`.
fn strip_timestamps(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let mut trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.contains("-->") {
            match trimmed.find(']') {
                Some(end) => trimmed = trimmed[end + 1..].trim(),
                None => continue,
            }
        }
        if trimmed.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(trimmed);
    }
    out
}

fn models_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("models")
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    executable_bits(&meta)
}

#[cfg(unix)]
fn executable_bits(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn executable_bits(_meta: &std::fs::Metadata) -> bool {
    true
}

fn with_extension(name: &str) -> Vec<String> {
    if cfg!(windows) {
        vec![format!("{name}.exe"), name.to_string()]
    } else {
        vec![name.to_string()]
    }
}

fn find_binary(data_dir: &Path) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    for name in BINARY_NAMES {
        for variant in with_extension(name) {
            candidates.push(models_dir(data_dir).join(&variant));
            candidates.push(data_dir.join("whisper").join(&variant));
            if let Some(path) = search_path(&variant) {
                candidates.push(path);
            }
        }
    }
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        for name in BINARY_NAMES {
            for variant in with_extension(name) {
                candidates.push(
                    PathBuf::from(&local_app_data)
                        .join("KAAL")
                        .join("whisper")
                        .join(&variant),
                );
            }
        }
    }
    candidates.into_iter().find(|path| is_executable(path))
}

fn search_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| is_executable(candidate))
}

fn find_model(data_dir: &Path) -> Option<PathBuf> {
    let dirs = [
        models_dir(data_dir),
        data_dir.join("whisper"),
        data_dir.join("models").join("whisper"),
    ];
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut found: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_file()
                    && path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| {
                            ext.eq_ignore_ascii_case("bin") || ext.eq_ignore_ascii_case("gguf")
                        })
            })
            .collect();
        found.sort();
        if let Some(path) = found.into_iter().next() {
            return Some(path);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_everything_is_reported_not_hidden() {
        let dir = tempfile::tempdir().unwrap();
        let status = LocalWhisper::discover(dir.path(), None, None);
        assert!(!status.available);
        assert!(status.detail.contains("optional"));
    }

    #[test]
    fn a_bad_explicit_binary_is_explained() {
        let dir = tempfile::tempdir().unwrap();
        let status = LocalWhisper::discover(dir.path(), Some("/nope/whisper-cli"), None);
        assert!(!status.available);
        assert!(status.detail.contains("does not exist"));
    }

    #[test]
    fn model_without_binary_reports_the_missing_half() {
        let dir = tempfile::tempdir().unwrap();
        let models = dir.path().join("models");
        std::fs::create_dir_all(&models).unwrap();
        std::fs::write(models.join("ggml-base.en.bin"), b"fake").unwrap();
        let status = LocalWhisper::discover(dir.path(), None, None);
        assert!(!status.available);
        assert!(status.detail.contains("no whisper.cpp binary"));
    }

    #[test]
    fn timestamps_are_stripped() {
        let text =
            "[00:00:00.000 --> 00:00:02.000]  hello\n[00:00:02.000 --> 00:00:03.000]  world\n";
        assert_eq!(strip_timestamps(text), "hello world");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn runs_the_binary_and_reads_the_transcript_file() {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("fake-whisper");
        let mut file = std::fs::File::create(&binary).unwrap();
        // Emulate whisper.cpp: parse `-of <prefix>` and write `<prefix>.txt`.
        writeln!(
            file,
            "#!/bin/sh\nout=\"\"\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = \"-of\" ]; then out=\"$2\"; fi\n  shift\ndone\necho \" hello from the local model \" > \"$out.txt\"\n"
        )
        .unwrap();
        drop(file);
        let mut perms = std::fs::metadata(&binary).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&binary, perms).unwrap();
        let model = dir.path().join("ggml-tiny.bin");
        std::fs::write(&model, b"model").unwrap();

        let stt = LocalWhisper::new(&binary, &model);
        let transcript = stt
            .transcribe(AudioInput {
                bytes: crate::tests::tiny_wav(),
                mime: "audio/wav".into(),
                sample_rate: 16_000,
            })
            .await
            .unwrap();
        assert_eq!(transcript.text, "hello from the local model");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_failing_binary_surfaces_its_message() {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("broken-whisper");
        let mut file = std::fs::File::create(&binary).unwrap();
        writeln!(
            file,
            "#!/bin/sh\necho 'error: failed to load model' >&2\nexit 3\n"
        )
        .unwrap();
        drop(file);
        let mut perms = std::fs::metadata(&binary).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&binary, perms).unwrap();
        let model = dir.path().join("ggml-tiny.bin");
        std::fs::write(&model, b"model").unwrap();

        let stt = LocalWhisper::new(&binary, &model);
        let error = stt
            .transcribe(AudioInput {
                bytes: crate::tests::tiny_wav(),
                mime: "audio/wav".into(),
                sample_rate: 16_000,
            })
            .await
            .unwrap_err();
        assert!(error.to_string().contains("failed to load model"));
    }

    #[tokio::test]
    async fn rejects_non_wav_audio() {
        let stt = LocalWhisper::new("/bin/true", "/tmp/model.bin");
        let error = stt
            .transcribe(AudioInput {
                bytes: vec![1, 2, 3],
                mime: "audio/webm".into(),
                sample_rate: 48_000,
            })
            .await
            .unwrap_err();
        assert!(matches!(error, KaalError::InvalidInput(_)));
    }
}
