//! Security primitives: credential storage, permission policy, audit trail and
//! cryptographic helpers. Nothing in KAAL touches a privileged OS API without
//! passing through this crate.

pub mod audit;
pub mod credentials;
pub mod crypto;
pub mod policy;

pub use audit::{AuditLog, FileAuditLog, MemoryAuditLog, SharedAuditLog};
pub use credentials::{
    CredentialStore, FileCredentialStore, MemoryCredentialStore, SecretString,
    SharedCredentialStore, default_store,
};
pub use crypto::{constant_time_eq, hmac_sha256_hex, sha256_hex, verify_hmac_sha256};
pub use policy::{
    ApprovalRegistry, PermissionPolicy, Verdict, action_hash, canonical_json,
    is_destructive_command,
};

#[cfg(windows)]
pub use credentials::WindowsCredentialStore;
