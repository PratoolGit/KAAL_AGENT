//! Local, zero-API-key text-to-speech engines:
//! 1. **Piper TTS** (optional neural offline voice, auto-detected from data dir or `PATH`).
//! 2. **Windows SAPI** (`System.Speech.Synthesis.SpeechSynthesizer`) via hidden PowerShell
//!    with text passed strictly on stdin so there is no shell interpolation or console window.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use kaal_core::{KaalError, Result};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::providers::AudioClip;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Result of probing the machine for an offline backend TTS engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalTtsStatus {
    pub available: bool,
    pub engine: Option<String>,
    pub detail: String,
}

/// Probe for Piper TTS first, then Windows built-in SAPI.
pub fn discover(data_dir: &Path) -> LocalTtsStatus {
    if find_piper(data_dir).is_some() {
        return LocalTtsStatus {
            available: true,
            engine: Some("piper".into()),
            detail: "Local Piper neural TTS model detected.".into(),
        };
    }
    if cfg!(windows) {
        return LocalTtsStatus {
            available: true,
            engine: Some("windows-sapi".into()),
            detail: "Windows built-in speech synthesizer ready (offline, no key).".into(),
        };
    }
    LocalTtsStatus {
        available: false,
        engine: None,
        detail: "No local backend TTS engine installed (install Piper or use browser voices)."
            .into(),
    }
}

/// Synthesize speech locally using Piper (if installed) or Windows SAPI.
pub async fn synthesize(
    data_dir: &Path,
    text: &str,
    voice: Option<&str>,
    rate: f32,
) -> Result<AudioClip> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(KaalError::InvalidInput("nothing to speak".into()));
    }
    if let Some((binary, model)) = find_piper(data_dir) {
        return run_piper(&binary, &model, trimmed, rate).await;
    }
    #[cfg(windows)]
    {
        return run_windows_sapi(trimmed, voice, rate).await;
    }
    #[cfg(not(windows))]
    {
        let _ = voice;
        let _ = rate;
        Err(KaalError::Config(
            "No local TTS engine is available on this platform. Install Piper or add an OpenAI key."
                .into(),
        ))
    }
}

fn find_piper(data_dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let binary = find_piper_binary(data_dir)?;
    let model = find_piper_model(data_dir)?;
    Some((binary, model))
}

fn find_piper_binary(data_dir: &Path) -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        &["piper.exe", "piper"]
    } else {
        &["piper"]
    };
    let bin_dir = data_dir.join("bin");
    for name in names {
        let candidate = bin_dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        let nested = bin_dir.join("piper").join(name);
        if nested.is_file() {
            return Some(nested);
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn find_piper_model(data_dir: &Path) -> Option<PathBuf> {
    let models_dir = data_dir.join("models");
    let entries = std::fs::read_dir(&models_dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("onnx"))
        {
            return Some(path);
        }
    }
    None
}

async fn run_piper(binary: &Path, model: &Path, text: &str, rate: f32) -> Result<AudioClip> {
    let workdir = tempfile::Builder::new()
        .prefix("kaal-piper-")
        .tempdir()
        .map_err(|e| KaalError::Internal(format!("cannot create temp dir: {e}")))?;
    let out_wav = workdir.path().join("speech.wav");
    let length_scale = (1.0 / rate.clamp(0.5, 2.0)).clamp(0.5, 2.0);

    let mut cmd = Command::new(binary);
    cmd.arg("--model")
        .arg(model)
        .arg("--length_scale")
        .arg(format!("{length_scale:.2}"))
        .arg("--output_file")
        .arg(&out_wav)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| KaalError::Internal(format!("failed to start piper TTS: {e}")))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(text.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }
    let output = tokio::time::timeout(Duration::from_secs(60), child.wait_with_output())
        .await
        .map_err(|_| KaalError::Timeout("piper TTS timed out".into()))?
        .map_err(|e| KaalError::Internal(format!("piper TTS failed: {e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(KaalError::Provider(format!(
            "piper TTS exited with error: {}",
            stderr.trim()
        )));
    }
    let bytes = tokio::fs::read(&out_wav)
        .await
        .map_err(|e| KaalError::Internal(format!("failed to read piper WAV: {e}")))?;
    if bytes.len() <= 44 {
        return Err(KaalError::Provider("piper produced empty audio".into()));
    }
    Ok(AudioClip {
        bytes,
        mime: "audio/wav".into(),
    })
}

#[cfg(windows)]
async fn run_windows_sapi(text: &str, voice: Option<&str>, rate: f32) -> Result<AudioClip> {
    let workdir = tempfile::Builder::new()
        .prefix("kaal-sapi-")
        .tempdir()
        .map_err(|e| KaalError::Internal(format!("cannot create temp dir: {e}")))?;
    let out_wav = workdir.path().join("speech.wav");
    let out_path = out_wav.to_string_lossy().replace('\'', "''");
    // Map [0.5..2.0] playback multiplier to SAPI integer rate [-6..6].
    let sapi_rate = ((rate.clamp(0.5, 2.0) - 1.0) * 6.0).round() as i32;
    let voice_name = voice
        .map(str::trim)
        .filter(|v| !v.is_empty() && v.len() < 120)
        .map(|v| v.replace('\'', "''"));

    let select_voice = match voice_name {
        Some(name) => format!(
            "try {{ $s.SelectVoice('{name}') }} catch {{ \
               $m = $s.GetInstalledVoices() | Where-Object {{ $_.VoiceInfo.Name -like '*{name}*' }} | Select-Object -First 1; \
               if ($m) {{ $s.SelectVoice($m.VoiceInfo.Name) }} \
             }};"
        ),
        None => String::new(),
    };

    // Read text strictly from UTF-8 stdin so arbitrary content can never break quoting.
    let script = format!(
        "[Console]::InputEncoding = [System.Text.Encoding]::UTF8; \
         Add-Type -AssemblyName System.Speech; \
         $t = [Console]::In.ReadToEnd(); \
         if ([string]::IsNullOrWhiteSpace($t)) {{ exit 2 }}; \
         $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
         $s.Rate = {sapi_rate}; \
         {select_voice} \
         $s.SetOutputToWaveFile('{out_path}'); \
         $s.Speak($t); \
         $s.Dispose();"
    );

    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &script,
    ])
    .creation_flags(CREATE_NO_WINDOW)
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| KaalError::Internal(format!("failed to invoke Windows SAPI: {e}")))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(text.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }
    let output = tokio::time::timeout(Duration::from_secs(45), child.wait_with_output())
        .await
        .map_err(|_| KaalError::Timeout("Windows speech synthesis timed out".into()))?
        .map_err(|e| KaalError::Internal(format!("Windows speech synthesis failed: {e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(KaalError::Provider(format!(
            "Windows speech synthesis failed: {}",
            stderr.trim()
        )));
    }
    let bytes = tokio::fs::read(&out_wav)
        .await
        .map_err(|e| KaalError::Internal(format!("failed to read synthesized WAV: {e}")))?;
    if bytes.len() <= 44 {
        return Err(KaalError::Provider(
            "Windows speech synthesizer produced empty audio".into(),
        ));
    }
    Ok(AudioClip {
        bytes,
        mime: "audio/wav".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discover_reports_honest_status_without_piper() {
        let dir = tempfile::tempdir().unwrap();
        let status = discover(dir.path());
        if cfg!(windows) {
            assert!(status.available);
            assert_eq!(status.engine.as_deref(), Some("windows-sapi"));
        } else {
            assert!(!status.available || status.engine.as_deref() == Some("piper"));
        }
    }

    #[tokio::test]
    async fn synthesize_rejects_empty_text() {
        let dir = tempfile::tempdir().unwrap();
        let err = synthesize(dir.path(), "   ", None, 1.0).await.unwrap_err();
        assert!(matches!(err, KaalError::InvalidInput(_)));
    }
}
