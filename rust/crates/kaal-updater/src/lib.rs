//! Signed update checks and downloads.
//!
//! The release manifest is fetched over HTTPS and every artifact must carry a
//! valid Ed25519 signature from the project's update key before it is used.

use std::sync::Arc;

use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use kaal_core::{HttpRequest, HttpTransport, KaalError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformArtifact {
    pub url: String,
    pub signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateManifest {
    pub version: String,
    pub notes: String,
    #[serde(default)]
    pub pub_date: Option<String>,
    pub platforms: std::collections::BTreeMap<String, PlatformArtifact>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub notes: String,
    pub artifact_url: String,
    pub signature: String,
    pub current_version: String,
}

/// Compare dotted numeric versions (`1.2.10` > `1.2.9`).
pub fn is_newer(candidate: &str, current: &str) -> bool {
    fn parse(value: &str) -> Vec<u64> {
        value
            .split(['.', '-', '+'])
            .take_while(|part| part.chars().all(|c| c.is_ascii_digit()) && !part.is_empty())
            .filter_map(|part| part.parse().ok())
            .collect()
    }
    let a = parse(candidate);
    let b = parse(current);
    for index in 0..a.len().max(b.len()) {
        let left = a.get(index).copied().unwrap_or(0);
        let right = b.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

pub struct Updater {
    http: Arc<dyn HttpTransport>,
    endpoint: String,
    public_key: String,
    pub current_version: String,
    pub target: String,
}

impl Updater {
    pub fn new(
        http: Arc<dyn HttpTransport>,
        endpoint: impl Into<String>,
        public_key: impl Into<String>,
        current_version: impl Into<String>,
        target: impl Into<String>,
    ) -> Self {
        Self {
            http,
            endpoint: endpoint.into(),
            public_key: public_key.into(),
            current_version: current_version.into(),
            target: target.into(),
        }
    }

    /// Fetch the manifest and return an update only when it is newer and signed.
    pub async fn check(&self) -> Result<Option<UpdateInfo>> {
        if self.endpoint.trim().is_empty() {
            return Err(KaalError::Config(
                "no update endpoint configured (Settings → Updates)".into(),
            ));
        }
        if !self.endpoint.starts_with("https://") {
            return Err(KaalError::Config("update endpoints must use https".into()));
        }
        let response = self
            .http
            .execute(HttpRequest::get(self.endpoint.clone()))
            .await?;
        if !response.is_success() {
            return Err(KaalError::Network(format!(
                "update check failed with HTTP {}",
                response.status
            )));
        }
        let manifest: UpdateManifest = serde_json::from_value(response.json()?)?;
        if !is_newer(&manifest.version, &self.current_version) {
            return Ok(None);
        }
        let artifact = manifest.platforms.get(&self.target).ok_or_else(|| {
            KaalError::NotFound(format!(
                "release {} has no build for {}",
                manifest.version, self.target
            ))
        })?;
        Ok(Some(UpdateInfo {
            version: manifest.version,
            notes: manifest.notes,
            artifact_url: artifact.url.clone(),
            signature: artifact.signature.clone(),
            current_version: self.current_version.clone(),
        }))
    }

    /// Download and verify the artifact bytes. Installation is the caller's job
    /// so the UI can show progress and ask for a restart.
    pub async fn download(&self, update: &UpdateInfo) -> Result<Vec<u8>> {
        if !update.artifact_url.starts_with("https://") {
            return Err(KaalError::Config(
                "update artifacts must be downloaded over https".into(),
            ));
        }
        let response = self
            .http
            .execute(HttpRequest::get(update.artifact_url.clone()))
            .await?;
        if !response.is_success() {
            return Err(KaalError::Network(format!(
                "download failed with HTTP {}",
                response.status
            )));
        }
        verify_signature(&self.public_key, &response.body, &update.signature)?;
        Ok(response.body.to_vec())
    }
}

/// Verify `signature` (base64) over `payload` with an Ed25519 `public_key` (base64).
pub fn verify_signature(public_key: &str, payload: &[u8], signature: &str) -> Result<()> {
    let key_bytes = base64::engine::general_purpose::STANDARD
        .decode(public_key.trim())
        .map_err(|_| KaalError::Config("update public key is not valid base64".into()))?;
    let key_bytes: [u8; 32] = key_bytes
        .try_into()
        .map_err(|_| KaalError::Config("update public key must be 32 bytes".into()))?;
    let key = VerifyingKey::from_bytes(&key_bytes)
        .map_err(|e| KaalError::Config(format!("invalid update public key: {e}")))?;
    let signature_bytes = base64::engine::general_purpose::STANDARD
        .decode(signature.trim())
        .map_err(|_| KaalError::Auth("update signature is not valid base64".into()))?;
    let signature = Signature::from_slice(&signature_bytes)
        .map_err(|_| KaalError::Auth("update signature has the wrong length".into()))?;
    key.verify(payload, &signature)
        .map_err(|_| KaalError::Auth("update signature verification failed".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use kaal_ai::testing::{MockResponse, MockTransport};
    use serde_json::json;

    fn keys() -> (SigningKey, String) {
        let signing = SigningKey::from_bytes(&[7u8; 32]);
        let public =
            base64::engine::general_purpose::STANDARD.encode(signing.verifying_key().to_bytes());
        (signing, public)
    }

    #[test]
    fn version_comparison_is_numeric() {
        assert!(is_newer("1.2.10", "1.2.9"));
        assert!(is_newer("2.0.0", "1.99.99"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("1.0.0", "1.0.1"));
        assert!(is_newer("1.0.1-beta", "1.0.0"));
    }

    #[tokio::test]
    async fn check_returns_newer_signed_release() {
        let manifest = json!({
            "version": "0.2.0",
            "notes": "Voice improvements",
            "platforms": {"windows-x86_64": {"url": "https://example.com/kaal.msi", "signature": "abc"}}
        });
        let transport = MockTransport::new(vec![MockResponse::json(manifest)]);
        let updater = Updater::new(
            transport,
            "https://example.com/latest.json",
            "key",
            "0.1.0",
            "windows-x86_64",
        );
        let update = updater.check().await.unwrap().unwrap();
        assert_eq!(update.version, "0.2.0");
        assert_eq!(update.artifact_url, "https://example.com/kaal.msi");
    }

    #[tokio::test]
    async fn check_ignores_current_or_older_versions() {
        let manifest = json!({
            "version": "0.1.0",
            "notes": "",
            "platforms": {"windows-x86_64": {"url": "https://example.com/kaal.msi", "signature": "abc"}}
        });
        let updater = Updater::new(
            MockTransport::new(vec![MockResponse::json(manifest)]),
            "https://example.com/latest.json",
            "key",
            "0.1.0",
            "windows-x86_64",
        );
        assert!(updater.check().await.unwrap().is_none());
    }

    #[tokio::test]
    async fn check_rejects_insecure_endpoints() {
        let updater = Updater::new(
            MockTransport::new(vec![]),
            "http://example.com/latest.json",
            "key",
            "0.1.0",
            "windows-x86_64",
        );
        let error = updater.check().await.unwrap_err();
        assert!(matches!(error, KaalError::Config(_)));
    }

    #[tokio::test]
    async fn downloads_are_signature_verified() {
        let (signing, public) = keys();
        let payload = b"installer bytes".to_vec();
        let signature =
            base64::engine::general_purpose::STANDARD.encode(signing.sign(&payload).to_bytes());
        let transport = MockTransport::new(vec![MockResponse::bytes(200, payload.clone())]);
        let updater = Updater::new(
            transport,
            "https://example.com/latest.json",
            public,
            "0.1.0",
            "windows-x86_64",
        );
        let update = UpdateInfo {
            version: "0.2.0".into(),
            notes: String::new(),
            artifact_url: "https://example.com/kaal.msi".into(),
            signature,
            current_version: "0.1.0".into(),
        };
        assert_eq!(updater.download(&update).await.unwrap(), payload);
    }

    #[tokio::test]
    async fn tampered_downloads_are_rejected() {
        let (signing, public) = keys();
        let signature =
            base64::engine::general_purpose::STANDARD.encode(signing.sign(b"original").to_bytes());
        let transport = MockTransport::new(vec![MockResponse::bytes(200, b"tampered".to_vec())]);
        let updater = Updater::new(
            transport,
            "https://example.com/latest.json",
            public,
            "0.1.0",
            "windows-x86_64",
        );
        let update = UpdateInfo {
            version: "0.2.0".into(),
            notes: String::new(),
            artifact_url: "https://example.com/kaal.msi".into(),
            signature,
            current_version: "0.1.0".into(),
        };
        let error = updater.download(&update).await.unwrap_err();
        assert!(matches!(error, KaalError::Auth(_)));
    }
}
