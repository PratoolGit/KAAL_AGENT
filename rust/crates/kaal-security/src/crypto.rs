//! Cryptographic helpers: webhook signature verification and secret sealing.

use hmac::digest::KeyInit;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

/// Hex-encoded HMAC-SHA256, used for webhook signatures.
pub fn hmac_sha256_hex(secret: &str, payload: &[u8]) -> String {
    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts keys of any length");
    mac.update(payload);
    hex::encode(mac.finalize().into_bytes())
}

/// Constant-time comparison to avoid signature timing leaks.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Verify an HMAC signature in either raw hex or `sha256=<hex>` form.
pub fn verify_hmac_sha256(secret: &str, payload: &[u8], signature: &str) -> bool {
    let provided = signature
        .strip_prefix("sha256=")
        .unwrap_or(signature)
        .trim()
        .to_ascii_lowercase();
    let expected = hmac_sha256_hex(secret, payload);
    constant_time_eq(expected.as_bytes(), provided.as_bytes())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Short, non-reversible fingerprint safe to log.
pub fn fingerprint(secret: &str) -> String {
    sha256_hex(secret.as_bytes())[..12].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_verification_accepts_valid_signatures_only() {
        let secret = "webhook-secret";
        let payload = br#"{"event":"message"}"#;
        let signature = hmac_sha256_hex(secret, payload);
        assert!(verify_hmac_sha256(secret, payload, &signature));
        assert!(verify_hmac_sha256(
            secret,
            payload,
            &format!("sha256={signature}")
        ));
        assert!(!verify_hmac_sha256(secret, payload, "deadbeef"));
        assert!(!verify_hmac_sha256("other", payload, &signature));
        assert!(!verify_hmac_sha256(secret, b"tampered", &signature));
    }

    #[test]
    fn fingerprints_do_not_leak() {
        let fp = fingerprint("super-secret-value");
        assert_eq!(fp.len(), 12);
        assert!(!fp.contains("super"));
    }
}
