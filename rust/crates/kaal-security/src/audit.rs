//! Append-only audit trail. Every privileged action is recorded with secrets
//! redacted, and the trail is readable from the Activity screen.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use kaal_core::text::redact_secrets;
use kaal_core::{AuditEntry, AuditId, KaalError, PermissionCategory, Result};
use parking_lot::Mutex;
use serde_json::json;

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
/// the trail trivial to export.
#[derive(Debug, Clone)]
pub struct FileAuditLog {
    path: PathBuf,
}

impl FileAuditLog {
    pub fn new(logs_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(logs_dir)?;
        Ok(Self {
            path: logs_dir.join("audit.jsonl"),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[async_trait]
impl AuditLog for FileAuditLog {
    async fn record(&self, entry: AuditEntry) {
        let line = json!({
            "id": entry.id.to_string(),
            "action": entry.action,
            "category": entry.category.as_str(),
            "target": entry.target,
            "outcome": entry.outcome,
            "detail": entry.detail.map(|d| redact_secrets(&d)),
            "createdAt": entry.created_at,
        })
        .to_string();
        let path = self.path.clone();
        let _ = tokio::task::spawn_blocking(move || {
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
            {
                let _ = writeln!(file, "{line}");
            }
        })
        .await;
    }

    async fn recent(&self, limit: usize) -> Result<Vec<AuditEntry>> {
        let path = self.path.clone();
        tokio::task::spawn_blocking(move || {
            let content = match std::fs::read_to_string(&path) {
                Ok(c) => c,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
                Err(e) => return Err(KaalError::Storage(e.to_string())),
            };
            let mut entries = Vec::new();
            for line in content.lines().rev().take(limit) {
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
        target,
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
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let raw = std::fs::read_to_string(log.path()).unwrap();
        assert!(!raw.contains("sk-abcdefghijklmnopqrstuvwx"));
        let recent = log.recent(5).await.unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].outcome, "ok");
    }
}
