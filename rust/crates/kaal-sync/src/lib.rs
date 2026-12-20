//! Hybrid sync: an offline queue plus provider-agnostic push/pull.
//!
//! Local SQLite is always the source of truth. Cloud sync is optional, queued
//! while offline, retried, and never allowed to overwrite newer local records.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use kaal_core::{Result, SyncEntity, SyncOperation, SyncQueueItem};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRecord {
    pub entity: SyncEntity,
    pub entity_id: String,
    pub revision: i64,
    pub deleted: bool,
    pub payload: Value,
    pub updated_at: DateTime<Utc>,
}

#[async_trait]
pub trait SyncProvider: Send + Sync {
    fn name(&self) -> &str;
    async fn push(&self, items: &[SyncQueueItem]) -> Result<()>;
    async fn pull(&self, since: Option<DateTime<Utc>>) -> Result<Vec<RemoteRecord>>;
}

/// Applies pulled records to local storage and reports local revisions.
#[async_trait]
pub trait LocalState: Send + Sync {
    async fn local_revision(&self, entity: SyncEntity, id: &str) -> Result<Option<i64>>;
    async fn apply(&self, record: &RemoteRecord) -> Result<()>;
    async fn save_conflict_copy(&self, record: &RemoteRecord, suffix: &str) -> Result<()>;
}

/// Folder-backed provider: works with a OneDrive/Dropbox/network folder and is
/// the reference implementation for other providers.
pub struct FolderSyncProvider {
    root: PathBuf,
}

impl FolderSyncProvider {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn file_for(&self, entity: SyncEntity, id: &str) -> PathBuf {
        self.root.join(entity.as_str()).join(format!("{id}.json"))
    }
}

const ENTITIES: [SyncEntity; 5] = [
    SyncEntity::Conversation,
    SyncEntity::Message,
    SyncEntity::Memory,
    SyncEntity::Setting,
    SyncEntity::Automation,
];

#[async_trait]
impl SyncProvider for FolderSyncProvider {
    fn name(&self) -> &str {
        "folder"
    }

    async fn push(&self, items: &[SyncQueueItem]) -> Result<()> {
        for item in items {
            let directory = self.root.join(item.entity.as_str());
            tokio::fs::create_dir_all(&directory).await?;
            let record = RemoteRecord {
                entity: item.entity,
                entity_id: item.entity_id.clone(),
                revision: item.revision,
                deleted: item.operation == SyncOperation::Delete,
                payload: item.payload.clone(),
                updated_at: item.updated_at,
            };
            let path = self.file_for(item.entity, &item.entity_id);
            let temp = path.with_extension("json.tmp");
            tokio::fs::write(&temp, serde_json::to_vec_pretty(&record)?).await?;
            tokio::fs::rename(&temp, &path).await?;
        }
        Ok(())
    }

    async fn pull(&self, since: Option<DateTime<Utc>>) -> Result<Vec<RemoteRecord>> {
        let mut out = Vec::new();
        for entity in ENTITIES {
            let directory = self.root.join(entity.as_str());
            let Ok(mut entries) = tokio::fs::read_dir(&directory).await else {
                continue;
            };
            while let Some(entry) = entries.next_entry().await? {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                let Ok(bytes) = tokio::fs::read(&path).await else {
                    continue;
                };
                let Ok(record) = serde_json::from_slice::<RemoteRecord>(&bytes) else {
                    continue;
                };
                if let Some(since) = since {
                    if record.updated_at <= since {
                        continue;
                    }
                }
                out.push(record);
            }
        }
        Ok(out)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub pushed: usize,
    pub pulled: usize,
    pub applied: usize,
    pub skipped_newer_local: usize,
    pub conflicts: usize,
    pub failures: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictPolicy {
    /// Keep the newer revision; equal revisions with different data keep both.
    KeepBoth,
    /// Never overwrite local data; remote records are ignored.
    LocalWins,
}

pub struct SyncEngine {
    provider: Arc<dyn SyncProvider>,
    state: Arc<dyn LocalState>,
    device: String,
    queue: Mutex<VecDeque<SyncQueueItem>>,
    policy: ConflictPolicy,
    max_attempts: u32,
    last_pull: Mutex<Option<DateTime<Utc>>>,
}

impl SyncEngine {
    pub fn new(
        provider: Arc<dyn SyncProvider>,
        state: Arc<dyn LocalState>,
        device: impl Into<String>,
    ) -> Arc<Self> {
        Arc::new(Self {
            provider,
            state,
            device: device.into(),
            queue: Mutex::new(VecDeque::new()),
            policy: ConflictPolicy::KeepBoth,
            max_attempts: 5,
            last_pull: Mutex::new(None),
        })
    }

    pub fn with_policy(self: &Arc<Self>, policy: ConflictPolicy) -> Arc<Self> {
        Arc::new(Self {
            provider: self.provider.clone(),
            state: self.state.clone(),
            device: self.device.clone(),
            queue: Mutex::new(VecDeque::new()),
            policy,
            max_attempts: self.max_attempts,
            last_pull: Mutex::new(*self.last_pull.lock()),
        })
    }

    pub fn queued(&self) -> usize {
        self.queue.lock().len()
    }

    pub fn enqueue(
        &self,
        entity: SyncEntity,
        entity_id: impl Into<String>,
        operation: SyncOperation,
        payload: Value,
        revision: i64,
    ) -> SyncQueueItem {
        let now = Utc::now();
        let item = SyncQueueItem {
            id: kaal_core::SyncId::new(),
            entity,
            entity_id: entity_id.into(),
            operation,
            payload,
            revision,
            attempts: 0,
            last_error: None,
            created_at: now,
            updated_at: now,
        };
        self.queue.lock().push_back(item.clone());
        item
    }

    /// Push queued items. Failures stay queued with an incremented attempt count.
    pub async fn flush(&self, max: usize) -> SyncReport {
        let mut report = SyncReport::default();
        let batch: Vec<SyncQueueItem> = {
            let mut queue = self.queue.lock();
            let take = max.min(queue.len());
            queue.drain(0..take).collect()
        };
        if batch.is_empty() {
            return report;
        }
        match self.provider.push(&batch).await {
            Ok(()) => report.pushed = batch.len(),
            Err(error) => {
                report.failures.push(error.to_string());
                let mut queue = self.queue.lock();
                for mut item in batch {
                    item.attempts += 1;
                    item.last_error = Some(error.to_string());
                    item.updated_at = Utc::now();
                    if item.attempts < self.max_attempts {
                        queue.push_back(item);
                    }
                }
            }
        }
        report
    }

    pub async fn pull_and_apply(&self) -> SyncReport {
        let since = *self.last_pull.lock();
        let mut report = SyncReport::default();
        let records = match self.provider.pull(since).await {
            Ok(records) => records,
            Err(error) => {
                report.failures.push(error.to_string());
                return report;
            }
        };
        report.pulled = records.len();
        let mut newest = since;
        for record in records {
            newest = Some(match newest {
                Some(current) if current > record.updated_at => current,
                _ => record.updated_at,
            });
            let local = match self
                .state
                .local_revision(record.entity, &record.entity_id)
                .await
            {
                Ok(revision) => revision,
                Err(error) => {
                    report.failures.push(error.to_string());
                    continue;
                }
            };
            match local {
                Some(local) if local > record.revision => report.skipped_newer_local += 1,
                Some(local) if local == record.revision => {
                    if self.policy == ConflictPolicy::LocalWins {
                        report.skipped_newer_local += 1;
                    } else {
                        let suffix = self.device.clone();
                        if let Err(error) = self.state.save_conflict_copy(&record, &suffix).await {
                            report.failures.push(error.to_string());
                        } else {
                            report.conflicts += 1;
                        }
                    }
                }
                _ => match self.state.apply(&record).await {
                    Ok(()) => report.applied += 1,
                    Err(error) => report.failures.push(error.to_string()),
                },
            }
        }
        if newest.is_some() {
            *self.last_pull.lock() = newest;
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct MemoryState {
        records: Mutex<BTreeMap<(String, String), RemoteRecord>>,
        conflicts: Mutex<Vec<String>>,
    }

    impl MemoryState {
        fn seed(&self, record: RemoteRecord) {
            self.records.lock().insert(
                (record.entity.as_str().to_string(), record.entity_id.clone()),
                record,
            );
        }
        fn get(&self, entity: SyncEntity, id: &str) -> Option<RemoteRecord> {
            self.records
                .lock()
                .get(&(entity.as_str().to_string(), id.to_string()))
                .cloned()
        }
    }

    #[async_trait]
    impl LocalState for MemoryState {
        async fn local_revision(&self, entity: SyncEntity, id: &str) -> Result<Option<i64>> {
            Ok(self.get(entity, id).map(|record| record.revision))
        }
        async fn apply(&self, record: &RemoteRecord) -> Result<()> {
            self.seed(record.clone());
            Ok(())
        }
        async fn save_conflict_copy(&self, record: &RemoteRecord, suffix: &str) -> Result<()> {
            self.conflicts
                .lock()
                .push(format!("{}:{}", record.entity_id, suffix));
            Ok(())
        }
    }

    struct FailingProvider;

    #[async_trait]
    impl SyncProvider for FailingProvider {
        fn name(&self) -> &str {
            "failing"
        }
        async fn push(&self, _items: &[SyncQueueItem]) -> Result<()> {
            Err(kaal_core::KaalError::Network("offline".into()))
        }
        async fn pull(&self, _since: Option<DateTime<Utc>>) -> Result<Vec<RemoteRecord>> {
            Err(kaal_core::KaalError::Network("offline".into()))
        }
    }

    fn temp_root() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kaal-sync-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn remote(entity: SyncEntity, id: &str, revision: i64, payload: Value) -> RemoteRecord {
        RemoteRecord {
            entity,
            entity_id: id.into(),
            revision,
            deleted: false,
            payload,
            updated_at: Utc::now(),
        }
    }

    #[tokio::test]
    async fn queue_round_trips_through_a_folder() {
        let root = temp_root();
        let provider = Arc::new(FolderSyncProvider::new(root));
        let state = Arc::new(MemoryState::default());
        let engine = SyncEngine::new(provider.clone(), state, "device-a");
        engine.enqueue(
            SyncEntity::Memory,
            "mem-1",
            SyncOperation::Upsert,
            json!({"text": "prefers dark mode"}),
            3,
        );
        assert_eq!(engine.queued(), 1);
        assert_eq!(engine.flush(10).await.pushed, 1);
        assert_eq!(engine.queued(), 0);
        let pulled = provider.pull(None).await.unwrap();
        assert_eq!(pulled.len(), 1);
        assert_eq!(pulled[0].revision, 3);
        assert_eq!(pulled[0].payload["text"], "prefers dark mode");
    }

    #[tokio::test]
    async fn offline_pushes_stay_queued_for_retry() {
        let engine = SyncEngine::new(
            Arc::new(FailingProvider),
            Arc::new(MemoryState::default()),
            "device-a",
        );
        engine.enqueue(
            SyncEntity::Setting,
            "theme",
            SyncOperation::Upsert,
            json!({}),
            1,
        );
        let report = engine.flush(10).await;
        assert!(report.failures[0].contains("offline"));
        assert_eq!(engine.queued(), 1);
    }

    #[tokio::test]
    async fn newer_local_records_are_never_overwritten() {
        let root = temp_root();
        let state = Arc::new(MemoryState::default());
        state.seed(remote(
            SyncEntity::Setting,
            "theme",
            9,
            json!({"value": "local"}),
        ));
        let dir = root.join("setting");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("theme.json"),
            serde_json::to_vec(&remote(
                SyncEntity::Setting,
                "theme",
                4,
                json!({"value": "remote"}),
            ))
            .unwrap(),
        )
        .unwrap();
        let engine = SyncEngine::new(
            Arc::new(FolderSyncProvider::new(root)),
            state.clone(),
            "device-a",
        );
        let report = engine.pull_and_apply().await;
        assert_eq!(report.skipped_newer_local, 1);
        assert_eq!(
            state.get(SyncEntity::Setting, "theme").unwrap().payload["value"],
            "local"
        );
    }

    #[tokio::test]
    async fn equal_revisions_with_different_data_keep_both() {
        let root = temp_root();
        let state = Arc::new(MemoryState::default());
        state.seed(remote(
            SyncEntity::Memory,
            "mem",
            2,
            json!({"text": "local edit"}),
        ));
        let dir = root.join("memory");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("mem.json"),
            serde_json::to_vec(&remote(
                SyncEntity::Memory,
                "mem",
                2,
                json!({"text": "remote edit"}),
            ))
            .unwrap(),
        )
        .unwrap();
        let engine = SyncEngine::new(
            Arc::new(FolderSyncProvider::new(root)),
            state.clone(),
            "device-a",
        );
        let report = engine.pull_and_apply().await;
        assert_eq!(report.conflicts, 1);
        assert_eq!(state.conflicts.lock()[0], "mem:device-a");
        assert_eq!(
            state.get(SyncEntity::Memory, "mem").unwrap().payload["text"],
            "local edit"
        );
    }

    #[tokio::test]
    async fn newer_remote_records_are_applied() {
        let root = temp_root();
        let state = Arc::new(MemoryState::default());
        let dir = root.join("conversation");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("conv.json"),
            serde_json::to_vec(&remote(
                SyncEntity::Conversation,
                "conv",
                5,
                json!({"title": "Remote"}),
            ))
            .unwrap(),
        )
        .unwrap();
        let engine = SyncEngine::new(
            Arc::new(FolderSyncProvider::new(root)),
            state.clone(),
            "device-a",
        );
        let report = engine.pull_and_apply().await;
        assert_eq!(report.applied, 1);
        assert_eq!(
            state.get(SyncEntity::Conversation, "conv").unwrap().payload["title"],
            "Remote"
        );
    }
}
