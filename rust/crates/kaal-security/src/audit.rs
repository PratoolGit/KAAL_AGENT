//! Append-only audit trail. Every privileged action is recorded with secrets
//! redacted, and the trail is readable from the Activity screen.

use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use kaal_core::text::redact_secrets;
use kaal_core::{AuditEntry, AuditId, KaalError, PermissionCategory, Result};
use parking_lot::Mutex;
use serde_json::{Value, json};

const MAX_TAIL_BYTES: u64 = 1024 * 1024;
const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn line_hash(prev_hash: &str, canonical_without_hash: &str) -> String {
    crate::crypto::sha256_hex(format!("{prev_hash}\n{canonical_without_hash}").as_bytes())
}

fn read_tail_lines(path: &Path, max_bytes: u64) -> Result<Vec<String>> {
    let mut file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(KaalError::Storage(e.to_string())),
    };
    let len = file
        .metadata()
        .map_err(|e| KaalError::Storage(e.to_string()))?
        .len();
    let start = len.saturating_sub(max_bytes);
    file.seek(SeekFrom::Start(start))
        .map_err(|e| KaalError::Storage(e.to_string()))?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)
        .map_err(|e| KaalError::Storage(e.to_string()))?;
    let text = String::from_utf8_lossy(&buf);
    let slice = if start > 0 {
        match text.find('\n') {
            Some(idx) => &text[idx + 1..],
            None => return Ok(Vec::new()),
        }
    } else {
        text.as_ref()
    };
    Ok(slice.lines().map(str::to_string).collect())
}

fn read_last_hash(path: &Path) -> Result<String> {
    let file_len = match std::fs::metadata(path) {
        Ok(meta) => meta.len(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(GENESIS_HASH.to_string());
        }
        Err(e) => return Err(KaalError::Storage(e.to_string())),
    };
    if file_len == 0 {
        return Ok(GENESIS_HASH.to_string());
    }
    let lines = read_tail_lines(path, MAX_TAIL_BYTES)?;
    for line in lines.iter().rev() {
        if line.trim().is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(line)
            .map_err(|e| KaalError::Storage(format!("corrupt audit log tail: {e}")))?;
        if let Some(hash) = value.get("hash").and_then(Value::as_str) {
            return Ok(hash.to_string());
        }
    }
    if file_len > MAX_TAIL_BYTES {
        return Err(KaalError::Storage(
            "audit log trailing line exceeds tail buffer; refusing to reset hash chain".into(),
        ));
    }
    Ok(GENESIS_HASH.to_string())
}

#[async_trait]
pub trait AuditLog: Send + Sync {
    async fn record(&self, entry: AuditEntry);
    async fn recent(&self, limit: usize) -> Result<Vec<AuditEntry>>;
}

pub type SharedAuditLog = Arc<dyn AuditLog>;

#[derive(Debug, Default)]
pub struct MemoryAuditLog {
    entries: Mutex<Vec<AuditEntry>>,
}

impl MemoryAuditLog {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl AuditLog for MemoryAuditLog {
    async fn record(&self, entry: AuditEntry) {
        let mut entries = self.entries.lock();
        entries.push(entry);
        if entries.len() > 5_000 {
            entries.remove(0);
        }
    }

    async fn recent(&self, limit: usize) -> Result<Vec<AuditEntry>> {
        let entries = self.entries.lock();
        Ok(entries.iter().rev().take(limit).cloned().collect())
    }
}

/// JSON Lines audit file. One line per event keeps appends atomic and makes
/// the trail trivial to export. Lines are SHA-256 hash-chained for tamper
/// evidence.
#[derive(Debug, Clone)]
pub struct FileAuditLog {
    path: PathBuf,
    last_hash: Arc<tokio::sync::Mutex<Option<String>>>,
}

impl FileAuditLog {
    pub fn new(logs_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(logs_dir)?;
        Ok(Self {
            path: logs_dir.join("audit.jsonl"),
            last_hash: Arc::new(tokio::sync::Mutex::new(None)),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Verify the entire hash chain in `audit.jsonl`, returning the number of
    /// verified lines or an error if any line is missing, corrupted, or altered.
    pub async fn verify_chain(&self) -> Result<usize> {
        let path = self.path.clone();
        tokio::task::spawn_blocking(move || {
            let file = match std::fs::File::open(&path) {
                Ok(f) => f,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
                Err(e) => return Err(KaalError::Storage(e.to_string())),
            };
            let reader = BufReader::new(file);
            let mut expected_prev = GENESIS_HASH.to_string();
            let mut count = 0usize;
            for (idx, line_res) in reader.lines().enumerate() {
                let line_num = idx + 1;
                let line = line_res.map_err(|e| {
                    KaalError::Storage(format!("audit read error at line {line_num}: {e}"))
                })?;
                let mut value: Value = serde_json::from_str(&line).map_err(|e| {
                    KaalError::Storage(format!("invalid audit JSON at line {line_num}: {e}"))
                })?;
                let obj = value.as_object_mut().ok_or_else(|| {
                    KaalError::Storage(format!("audit line {line_num} is not a JSON object"))
                })?;
                let prev_hash = obj
                    .get("prevHash")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        KaalError::Storage(format!("audit line {line_num} missing prevHash"))
                    })?
                    .to_string();
                if !crate::crypto::constant_time_eq(prev_hash.as_bytes(), expected_prev.as_bytes())
                {
                    return Err(KaalError::Storage(format!(
                        "audit hash chain broken at line {line_num}: prevHash mismatch"
                    )));
                }
                let stored_hash = match obj.remove("hash") {
                    Some(Value::String(h)) => h,
                    _ => {
                        return Err(KaalError::Storage(format!(
                            "audit line {line_num} missing hash"
                        )));
                    }
                };
                let canonical = crate::policy::canonical_json(&value);
                let computed = line_hash(&prev_hash, &canonical);
                if !crate::crypto::constant_time_eq(computed.as_bytes(), stored_hash.as_bytes()) {
                    return Err(KaalError::Storage(format!(
                        "audit entry tampered at line {line_num}: hash mismatch"
                    )));
                }
                expected_prev = stored_hash;
                count += 1;
            }
            Ok(count)
        })
        .await
        .map_err(|e| KaalError::Internal(e.to_string()))?
    }
}

#[async_trait]
impl AuditLog for FileAuditLog {
    async fn record(&self, entry: AuditEntry) {
        let mut last_hash_guard = self.last_hash.lock().await;
        let cached_prev = last_hash_guard.clone();
        let path = self.path.clone();
        let target = entry.target.map(|t| redact_secrets(&t));
        let detail = entry.detail.map(|d| redact_secrets(&d));

        let result = tokio::task::spawn_blocking(move || -> Result<String> {
            let prev_hash = match cached_prev {
                Some(h) => h,
                None => read_last_hash(&path)?,
            };
            let mut payload = json!({
                "id": entry.id.to_string(),
                "action": entry.action,
                "category": entry.category.as_str(),
                "target": target,
                "outcome": entry.outcome,
                "detail": detail,
                "createdAt": entry.created_at,
                "prevHash": prev_hash,
            });
            let canonical = crate::policy::canonical_json(&payload);
            let hash = line_hash(&prev_hash, &canonical);
            if let Some(obj) = payload.as_object_mut() {
                obj.insert("hash".into(), Value::String(hash.clone()));
            }
            let line = payload.to_string();
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .map_err(|e| KaalError::Storage(e.to_string()))?;
            writeln!(file, "{line}").map_err(|e| KaalError::Storage(e.to_string()))?;
            file.flush()
                .map_err(|e| KaalError::Storage(e.to_string()))?;
            let _ = file.sync_data();
            Ok(hash)
        })
        .await;

        if let Ok(Ok(new_hash)) = result {
            *last_hash_guard = Some(new_hash);
        } else {
            tracing::warn!("failed to append tamper-evident audit entry");
        }
    }

    async fn recent(&self, limit: usize) -> Result<Vec<AuditEntry>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let path = self.path.clone();
        tokio::task::spawn_blocking(move || {
            let lines = read_tail_lines(&path, MAX_TAIL_BYTES)?;
            let mut entries = Vec::new();
            for line in lines.iter().rev().take(limit) {
                let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
                    continue;
                };
                let Some(category) = value
                    .get("category")
                    .and_then(|v| v.as_str())
                    .and_then(PermissionCategory::parse)
                else {
                    continue;
                };
                entries.push(AuditEntry {
                    id: value
                        .get("id")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.parse().ok())
                        .unwrap_or_else(AuditId::new),
                    action: value
                        .get("action")
                        .and_then(|v| v.as_str())
                        .unwrap_or("unknown")
                        .to_string(),
                    category,
                    target: value
                        .get("target")
                        .and_then(|v| v.as_str())
                        .map(str::to_string),
                    outcome: value
                        .get("outcome")
                        .and_then(|v| v.as_str())
                        .unwrap_or("unknown")
                        .to_string(),
                    detail: value
                        .get("detail")
                        .and_then(|v| v.as_str())
                        .map(str::to_string),
                    created_at: value
                        .get("createdAt")
                        .and_then(|v| serde_json::from_value(v.clone()).ok())
                        .unwrap_or_else(Utc::now),
                });
            }
            Ok(entries)
        })
        .await
        .map_err(|e| KaalError::Internal(e.to_string()))?
    }
}

/// Convenience constructor for a redacted audit entry.
pub fn entry(
    action: impl Into<String>,
    category: PermissionCategory,
    target: Option<String>,
    outcome: impl Into<String>,
    detail: Option<String>,
) -> AuditEntry {
    AuditEntry {
        id: AuditId::new(),
        action: action.into(),
        category,
        target: target.map(|t| redact_secrets(&t)),
        outcome: outcome.into(),
        detail: detail.map(|d| redact_secrets(&d)),
        created_at: Utc::now(),
    }
}

/// Millisecond timestamp helper used by activity logs.
pub fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

pub type Timestamp = DateTime<Utc>;

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn memory_log_keeps_newest_first() {
        let log = MemoryAuditLog::new();
        log.record(entry("a", PermissionCategory::ReadOnly, None, "ok", None))
            .await;
        log.record(entry("b", PermissionCategory::Shell, None, "denied", None))
            .await;
        let recent = log.recent(10).await.unwrap();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].action, "b");
    }

    #[tokio::test]
    async fn file_log_redacts_and_persists() {
        let dir = tempfile::tempdir().unwrap();
        let log = FileAuditLog::new(dir.path()).unwrap();
        log.record(entry(
            "shell.exec",
            PermissionCategory::Shell,
            Some("cmd".into()),
            "ok",
            Some("token sk-abcdefghijklmnopqrstuvwx".into()),
        ))
        .await;
        let raw = std::fs::read_to_string(log.path()).unwrap();
        assert!(!raw.contains("sk-abcdefghijklmnopqrstuvwx"));
        let recent = log.recent(5).await.unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].outcome, "ok");
    }

    #[tokio::test]
    async fn target_is_redacted_in_entry_and_file_log() {
        let dir = tempfile::tempdir().unwrap();
        let log = FileAuditLog::new(dir.path()).unwrap();
        let secret_url = "postgres://admin:supersecretpw@db.internal:5432/prod";
        let constructed = entry(
            "db.query",
            PermissionCategory::Network,
            Some(secret_url.into()),
            "ok",
            None,
        );
        assert!(
            !constructed
                .target
                .as_deref()
                .unwrap()
                .contains("supersecretpw")
        );

        // Bypass entry() to ensure FileAuditLog::record() also redacts target.
        let raw_entry = AuditEntry {
            id: AuditId::new(),
            action: "db.query".into(),
            category: PermissionCategory::Network,
            target: Some(secret_url.into()),
            outcome: "ok".into(),
            detail: None,
            created_at: Utc::now(),
        };
        log.record(raw_entry).await;
        let raw = std::fs::read_to_string(log.path()).unwrap();
        assert!(!raw.contains("supersecretpw"));
        assert!(raw.contains("[REDACTED]"));
        assert_eq!(log.verify_chain().await.unwrap(), 1);
    }

    #[tokio::test]
    async fn hash_chain_verifies_and_detects_tampering() {
        let dir = tempfile::tempdir().unwrap();
        let log = FileAuditLog::new(dir.path()).unwrap();
        for i in 0..3 {
            log.record(entry(
                format!("op.{i}"),
                PermissionCategory::ReadOnly,
                Some(format!("target.{i}")),
                "ok",
                None,
            ))
            .await;
        }
        assert_eq!(log.verify_chain().await.unwrap(), 3);

        // Reopening continues the chain seamlessly.
        let reopened = FileAuditLog::new(dir.path()).unwrap();
        reopened
            .record(entry(
                "op.3",
                PermissionCategory::ReadOnly,
                None,
                "ok",
                None,
            ))
            .await;
        assert_eq!(reopened.verify_chain().await.unwrap(), 4);

        let original = std::fs::read_to_string(log.path()).unwrap();
        let lines: Vec<&str> = original.lines().collect();

        // Modify line 2.
        let mut modified = lines.clone();
        let tampered_line = modified[1].replace("ok", "denied");
        modified[1] = &tampered_line;
        std::fs::write(log.path(), format!("{}\n", modified.join("\n"))).unwrap();
        assert!(log.verify_chain().await.is_err());

        // Delete middle line.
        let deleted = [lines[0], lines[2], lines[3]];
        std::fs::write(log.path(), format!("{}\n", deleted.join("\n"))).unwrap();
        assert!(log.verify_chain().await.is_err());
    }

    #[tokio::test]
    async fn concurrent_records_maintain_valid_chain() {
        let dir = tempfile::tempdir().unwrap();
        let log = FileAuditLog::new(dir.path()).unwrap();
        let mut handles = Vec::new();
        for i in 0..25 {
            let log_clone = log.clone();
            handles.push(tokio::spawn(async move {
                log_clone
                    .record(entry(
                        format!("concurrent.{i}"),
                        PermissionCategory::ReadOnly,
                        None,
                        "ok",
                        Some(format!("event {i}")),
                    ))
                    .await;
            }));
        }
        for handle in handles {
            handle.await.unwrap();
        }
        assert_eq!(log.verify_chain().await.unwrap(), 25);
    }

    #[tokio::test]
    async fn recent_uses_bounded_tail_read_over_one_mib() {
        let dir = tempfile::tempdir().unwrap();
        let log = FileAuditLog::new(dir.path()).unwrap();
        let mut file = std::fs::File::create(log.path()).unwrap();
        let padding = "x".repeat(1024);
        for i in 0..1200 {
            let line = json!({
                "id": AuditId::new().to_string(),
                "action": format!("bulk.{i}"),
                "category": "read_only",
                "target": null,
                "outcome": "ok",
                "detail": padding,
                "createdAt": Utc::now(),
                "prevHash": GENESIS_HASH,
                "hash": GENESIS_HASH,
            });
            writeln!(file, "{line}").unwrap();
        }
        file.flush().unwrap();
        let size = std::fs::metadata(log.path()).unwrap().len();
        assert!(
            size > MAX_TAIL_BYTES,
            "test file must exceed 1 MiB (got {size})"
        );

        let recent = log.recent(5).await.unwrap();
        assert_eq!(recent.len(), 5);
        assert_eq!(recent[0].action, "bulk.1199");
        assert_eq!(recent[4].action, "bulk.1195");
    }

    #[test]
    fn oversized_trailing_line_does_not_reset_hash_chain() {
        let dir = tempfile::tempdir().unwrap();
        let path_no_nl = dir.path().join("oversized_no_nl.jsonl");
        let big = "a".repeat((MAX_TAIL_BYTES as usize) + 128);
        std::fs::write(
            &path_no_nl,
            format!(r#"{{"hash":"deadbeef","pad":"{big}"}}"#),
        )
        .unwrap();
        let err = read_last_hash(&path_no_nl).unwrap_err();
        assert!(matches!(err, KaalError::Storage(_)));

        let path_with_nl = dir.path().join("oversized_with_nl.jsonl");
        std::fs::write(
            &path_with_nl,
            format!("{{\"hash\":\"deadbeef\",\"pad\":\"{big}\"}}\n"),
        )
        .unwrap();
        let err = read_last_hash(&path_with_nl).unwrap_err();
        assert!(matches!(err, KaalError::Storage(_)));
    }
}
