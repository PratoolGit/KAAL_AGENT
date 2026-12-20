//! Credential storage. Secrets never touch SQLite or logs: they live in the
//! Windows Credential Manager on Windows and in an AES-256-GCM encrypted vault
//! file elsewhere (used for development and for portable installs).

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use parking_lot::Mutex;
use rand::Rng;
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use kaal_core::{KaalError, Result};

/// A secret that redacts itself in `Debug`/`Display` and wipes memory on drop.
#[derive(Clone, Serialize, Deserialize)]
pub struct SecretString(String);

impl SecretString {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretString([REDACTED])")
    }
}

impl fmt::Display for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl Drop for SecretString {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

pub trait CredentialStore: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<SecretString>>;
    fn set(&self, key: &str, secret: &str) -> Result<()>;
    fn delete(&self, key: &str) -> Result<()>;
    fn list_keys(&self) -> Result<Vec<String>>;

    fn get_or_error(&self, key: &str) -> Result<SecretString> {
        self.get(key)?.ok_or_else(|| {
            KaalError::Auth(format!(
                "no credential stored for `{key}`; add it in Settings → Providers"
            ))
        })
    }
}

pub type SharedCredentialStore = Arc<dyn CredentialStore>;

// ---------------------------------------------------------------------------
// In-memory store (tests and ephemeral sessions)
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct MemoryCredentialStore {
    inner: Mutex<BTreeMap<String, String>>,
}

impl MemoryCredentialStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl CredentialStore for MemoryCredentialStore {
    fn get(&self, key: &str) -> Result<Option<SecretString>> {
        Ok(self
            .inner
            .lock()
            .get(key)
            .map(|v| SecretString::new(v.clone())))
    }

    fn set(&self, key: &str, secret: &str) -> Result<()> {
        self.inner
            .lock()
            .insert(key.to_string(), secret.to_string());
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<()> {
        self.inner.lock().remove(key);
        Ok(())
    }

    fn list_keys(&self) -> Result<Vec<String>> {
        Ok(self.inner.lock().keys().cloned().collect())
    }
}

// ---------------------------------------------------------------------------
// Encrypted file vault
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize, Default)]
struct VaultPayload {
    entries: BTreeMap<String, String>,
}

/// AES-256-GCM encrypted JSON vault. The master key lives in `master.key`
/// beside the vault with owner-only permissions.
pub struct FileCredentialStore {
    vault_path: PathBuf,
    key: [u8; 32],
}

impl FileCredentialStore {
    pub fn open(config_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(config_dir)?;
        let key_path = config_dir.join("master.key");
        let key = if key_path.exists() {
            let raw = std::fs::read(&key_path)?;
            let decoded = B64
                .decode(String::from_utf8_lossy(&raw).trim())
                .map_err(|e| KaalError::Config(format!("invalid master key encoding: {e}")))?;
            if decoded.len() != 32 {
                return Err(KaalError::Config(
                    "master key must be exactly 32 bytes".into(),
                ));
            }
            let mut key = [0u8; 32];
            key.copy_from_slice(&decoded);
            key
        } else {
            let mut key = [0u8; 32];
            rand::rng().fill_bytes(&mut key);
            write_private(&key_path, B64.encode(key).as_bytes())?;
            key
        };
        Ok(Self {
            vault_path: config_dir.join("credentials.vault"),
            key,
        })
    }

    fn load(&self) -> Result<VaultPayload> {
        if !self.vault_path.exists() {
            return Ok(VaultPayload::default());
        }
        let raw = B64
            .decode(std::fs::read_to_string(&self.vault_path)?.trim())
            .map_err(|e| KaalError::Config(format!("vault is corrupted: {e}")))?;
        if raw.len() < 12 {
            return Err(KaalError::Config("vault is truncated".into()));
        }
        let (nonce_bytes, ciphertext) = raw.split_at(12);
        let nonce_array: [u8; 12] = nonce_bytes
            .try_into()
            .map_err(|_| KaalError::Config("vault nonce is malformed".into()))?;
        let nonce: Nonce<_> = Nonce::from(nonce_array);
        let cipher = Aes256Gcm::new_from_slice(&self.key)
            .map_err(|e| KaalError::Internal(format!("cipher init failed: {e}")))?;
        let plaintext = cipher
            .decrypt(&nonce, ciphertext)
            .map_err(|_| KaalError::Config("vault decryption failed".into()))?;
        serde_json::from_slice(&plaintext).map_err(Into::into)
    }

    fn save(&self, payload: &VaultPayload) -> Result<()> {
        let mut nonce_bytes = [0u8; 12];
        rand::rng().fill_bytes(&mut nonce_bytes);
        let cipher = Aes256Gcm::new_from_slice(&self.key)
            .map_err(|e| KaalError::Internal(format!("cipher init failed: {e}")))?;
        let plaintext = serde_json::to_vec(payload)?;
        let nonce: Nonce<_> = Nonce::from(nonce_bytes);
        let ciphertext = cipher
            .encrypt(&nonce, plaintext.as_slice())
            .map_err(|_| KaalError::Internal("vault encryption failed".into()))?;
        let mut combined = nonce_bytes.to_vec();
        combined.extend_from_slice(&ciphertext);
        write_private(&self.vault_path, B64.encode(combined).as_bytes())
    }
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

impl CredentialStore for FileCredentialStore {
    fn get(&self, key: &str) -> Result<Option<SecretString>> {
        Ok(self.load()?.entries.remove(key).map(SecretString::new))
    }

    fn set(&self, key: &str, secret: &str) -> Result<()> {
        let mut payload = self.load()?;
        payload.entries.insert(key.to_string(), secret.to_string());
        self.save(&payload)
    }

    fn delete(&self, key: &str) -> Result<()> {
        let mut payload = self.load()?;
        payload.entries.remove(key);
        self.save(&payload)
    }

    fn list_keys(&self) -> Result<Vec<String>> {
        Ok(self.load()?.entries.keys().cloned().collect())
    }
}

// ---------------------------------------------------------------------------
// Windows Credential Manager
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub struct WindowsCredentialStore {
    prefix: String,
}

#[cfg(windows)]
impl Default for WindowsCredentialStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
impl WindowsCredentialStore {
    pub fn new() -> Self {
        Self {
            prefix: "KAAL/".into(),
        }
    }

    fn target(&self, key: &str) -> Vec<u16> {
        format!("{}{}", self.prefix, key)
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect()
    }
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::ptr;
    use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
        CredReadW, CredWriteW,
    };

    pub fn get(store: &WindowsCredentialStore, key: &str) -> Result<Option<SecretString>> {
        let target = store.target(key);
        let mut credential: *mut CREDENTIALW = ptr::null_mut();
        let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential) };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            if code == ERROR_NOT_FOUND {
                return Ok(None);
            }
            return Err(KaalError::Storage(format!(
                "Credential Manager read failed (error {code})"
            )));
        }
        let cred = unsafe { &*credential };
        let blob = unsafe {
            std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize)
        };
        let secret = String::from_utf8_lossy(blob).to_string();
        unsafe { CredFree(credential as *const _) };
        Ok(Some(SecretString::new(secret)))
    }

    pub fn set(store: &WindowsCredentialStore, key: &str, secret: &str) -> Result<()> {
        let mut target = store.target(key);
        let mut blob: Vec<u8> = secret.as_bytes().to_vec();
        let credential = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            Comment: ptr::null_mut(),
            LastWritten: Default::default(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: ptr::null_mut(),
            TargetAlias: ptr::null_mut(),
            UserName: ptr::null_mut(),
        };
        let ok = unsafe { CredWriteW(&credential, 0) };
        blob.zeroize();
        if ok == 0 {
            let code = unsafe { GetLastError() };
            return Err(KaalError::Storage(format!(
                "Credential Manager write failed (error {code})"
            )));
        }
        Ok(())
    }

    pub fn delete(store: &WindowsCredentialStore, key: &str) -> Result<()> {
        let target = store.target(key);
        let ok = unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            if code != ERROR_NOT_FOUND {
                return Err(KaalError::Storage(format!(
                    "Credential Manager delete failed (error {code})"
                )));
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
impl CredentialStore for WindowsCredentialStore {
    fn get(&self, key: &str) -> Result<Option<SecretString>> {
        win_impl::get(self, key)
    }

    fn set(&self, key: &str, secret: &str) -> Result<()> {
        win_impl::set(self, key, secret)
    }

    fn delete(&self, key: &str) -> Result<()> {
        win_impl::delete(self, key)
    }

    fn list_keys(&self) -> Result<Vec<String>> {
        // Enumerating the Windows vault requires CredEnumerateW; KAAL tracks
        // configured key names in SQLite, so listing here is unnecessary.
        Ok(Vec::new())
    }
}

/// Production store: Credential Manager on Windows, encrypted vault elsewhere.
pub fn default_store(config_dir: &Path) -> Result<SharedCredentialStore> {
    #[cfg(windows)]
    {
        let _ = config_dir;
        Ok(Arc::new(WindowsCredentialStore::new()))
    }
    #[cfg(not(windows))]
    {
        Ok(Arc::new(FileCredentialStore::open(config_dir)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_round_trips() {
        let store = MemoryCredentialStore::new();
        assert!(store.get("missing").unwrap().is_none());
        store.set("openai", "sk-test-value").unwrap();
        assert_eq!(
            store.get("openai").unwrap().unwrap().expose(),
            "sk-test-value"
        );
        assert_eq!(store.list_keys().unwrap(), vec!["openai"]);
        store.delete("openai").unwrap();
        assert!(store.get("openai").unwrap().is_none());
    }

    #[test]
    fn secrets_never_render() {
        let secret = SecretString::new("super-secret");
        assert!(!format!("{secret:?}").contains("super-secret"));
        assert!(!format!("{secret}").contains("super-secret"));
    }

    #[test]
    fn file_vault_encrypts_and_persists() {
        let dir = tempfile::tempdir().unwrap();
        {
            let store = FileCredentialStore::open(dir.path()).unwrap();
            store.set("github", "ghp_example_token_value").unwrap();
            let raw = std::fs::read_to_string(dir.path().join("credentials.vault")).unwrap();
            assert!(!raw.contains("ghp_example_token_value"));
        }
        let reopened = FileCredentialStore::open(dir.path()).unwrap();
        assert_eq!(
            reopened.get("github").unwrap().unwrap().expose(),
            "ghp_example_token_value"
        );
        reopened.delete("github").unwrap();
        assert!(reopened.get("github").unwrap().is_none());
    }

    #[test]
    fn missing_credential_produces_actionable_error() {
        let store = MemoryCredentialStore::new();
        let err = store.get_or_error("groq").unwrap_err();
        assert!(matches!(err, KaalError::Auth(_)));
        assert!(err.to_string().contains("Settings"));
    }
}
