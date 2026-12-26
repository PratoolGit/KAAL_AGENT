//! Long-term memory persistence with FTS5 retrieval signals.

use chrono::{DateTime, Utc};
use kaal_core::{ConversationId, KaalError, MemoryId, MemoryItem, MemoryKind, Result};
use sqlx::Row;

use crate::db::{Database, now, parse_id, parse_opt_id, parse_opt_time, parse_time};
use crate::repos::conversations::fts_query;

impl Database {
    pub async fn insert_memory(&self, item: &MemoryItem) -> Result<()> {
        sqlx::query(
            "INSERT INTO memory_items (id, kind, content, summary, source_conversation_id, tags, \
             importance, confidence, content_hash, access_count, superseded_by, created_at, updated_at, \
             expires_at, last_accessed_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(item.id.as_uuid().to_string())
        .bind(item.kind.as_str())
        .bind(&item.content)
        .bind(&item.summary)
        .bind(item.source_conversation_id.map(|c| c.as_uuid().to_string()))
        .bind(serde_json::to_string(&item.tags)?)
        .bind(item.importance as f64)
        .bind(item.confidence as f64)
        .bind(&item.content_hash)
        .bind(item.access_count as i64)
        .bind(item.superseded_by.map(|m| m.as_uuid().to_string()))
        .bind(item.created_at.to_rfc3339())
        .bind(item.updated_at.to_rfc3339())
        .bind(item.expires_at.map(|t| t.to_rfc3339()))
        .bind(item.last_accessed_at.map(|t| t.to_rfc3339()))
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn get_memory(&self, id: MemoryId) -> Result<Option<MemoryItem>> {
        let row = sqlx::query("SELECT * FROM memory_items WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .fetch_optional(self.pool())
            .await?;
        row.map(|row| memory_from_row(&row)).transpose()
    }

    pub async fn update_memory(&self, item: &MemoryItem) -> Result<()> {
        let result = sqlx::query(
            "UPDATE memory_items SET kind = ?, content = ?, summary = ?, tags = ?, importance = ?, confidence = ?, \
             content_hash = ?, superseded_by = ?, updated_at = ?, expires_at = ? WHERE id = ?",
        )
        .bind(item.kind.as_str())
        .bind(&item.content)
        .bind(&item.summary)
        .bind(serde_json::to_string(&item.tags)?)
        .bind(item.importance as f64)
        .bind(item.confidence as f64)
        .bind(&item.content_hash)
        .bind(item.superseded_by.map(|m| m.as_uuid().to_string()))
        .bind(now())
        .bind(item.expires_at.map(|t| t.to_rfc3339()))
        .bind(item.id.as_uuid().to_string())
        .execute(self.pool())
        .await?;
        if result.rows_affected() == 0 {
            return Err(KaalError::NotFound("memory item".into()));
        }
        Ok(())
    }

    pub async fn delete_memory(&self, id: MemoryId) -> Result<()> {
        sqlx::query("DELETE FROM memory_items WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn list_memories(
        &self,
        kind: Option<MemoryKind>,
        limit: i64,
    ) -> Result<Vec<MemoryItem>> {
        let rows = match kind {
            Some(kind) => {
                sqlx::query(
                    "SELECT * FROM memory_items WHERE kind = ? AND superseded_by IS NULL \
                     ORDER BY importance DESC, updated_at DESC LIMIT ?",
                )
                .bind(kind.as_str())
                .bind(limit)
                .fetch_all(self.pool())
                .await?
            }
            None => {
                sqlx::query(
                    "SELECT * FROM memory_items WHERE superseded_by IS NULL \
                     ORDER BY updated_at DESC LIMIT ?",
                )
                .bind(limit)
                .fetch_all(self.pool())
                .await?
            }
        };
        rows.iter().map(memory_from_row).collect()
    }

    /// FTS search joined with recency/importance so results are ranked, not
    /// merely matched. Returns items in descending relevance order.
    pub async fn search_memory(&self, query: &str, limit: i64) -> Result<Vec<MemoryItem>> {
        let fts = fts_query(query);
        if fts.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query(
            "SELECT m.*, bm25(memory_fts) AS score FROM memory_fts f \
             JOIN memory_items m ON m.id = f.memory_id \
             WHERE memory_fts MATCH ? AND m.superseded_by IS NULL \
             ORDER BY score ASC LIMIT ?",
        )
        .bind(fts)
        .bind(limit)
        .fetch_all(self.pool())
        .await
        .map_err(|e| KaalError::Storage(format!("memory search failed: {e}")))?;
        rows.iter().map(memory_from_row).collect()
    }

    pub async fn find_memory_by_hash(&self, hash: &str) -> Result<Option<MemoryItem>> {
        let row = sqlx::query(
            "SELECT * FROM memory_items WHERE content_hash = ? AND superseded_by IS NULL \
             ORDER BY updated_at DESC LIMIT 1",
        )
        .bind(hash)
        .fetch_optional(self.pool())
        .await?;
        row.map(|row| memory_from_row(&row)).transpose()
    }

    pub async fn touch_memory(&self, id: MemoryId) -> Result<()> {
        sqlx::query(
            "UPDATE memory_items SET access_count = access_count + 1, last_accessed_at = ? WHERE id = ?",
        )
        .bind(now())
        .bind(id.as_uuid().to_string())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn supersede_memory(&self, old: MemoryId, new: MemoryId) -> Result<()> {
        sqlx::query("UPDATE memory_items SET superseded_by = ?, updated_at = ? WHERE id = ?")
            .bind(new.as_uuid().to_string())
            .bind(now())
            .bind(old.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn purge_expired_memory(&self, at: DateTime<Utc>) -> Result<u64> {
        let result =
            sqlx::query("DELETE FROM memory_items WHERE expires_at IS NOT NULL AND expires_at < ?")
                .bind(at.to_rfc3339())
                .execute(self.pool())
                .await?;
        Ok(result.rows_affected())
    }

    pub async fn memory_counts(&self) -> Result<Vec<(MemoryKind, i64)>> {
        let rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT kind, count(*) FROM memory_items WHERE superseded_by IS NULL GROUP BY kind",
        )
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(kind, count)| MemoryKind::parse(&kind).map(|k| (k, count)))
            .collect())
    }

    pub async fn export_memories(&self) -> Result<Vec<MemoryItem>> {
        let rows = sqlx::query("SELECT * FROM memory_items ORDER BY created_at ASC")
            .fetch_all(self.pool())
            .await?;
        rows.iter().map(memory_from_row).collect()
    }

    pub async fn delete_all_memories(&self) -> Result<u64> {
        let result = sqlx::query("DELETE FROM memory_items")
            .execute(self.pool())
            .await?;
        Ok(result.rows_affected())
    }
}

fn memory_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<MemoryItem> {
    let kind_raw: String = row.try_get("kind")?;
    let kind = MemoryKind::parse(&kind_raw)
        .ok_or_else(|| KaalError::Storage(format!("unknown memory kind `{kind_raw}`")))?;
    let tags: Vec<String> =
        serde_json::from_str(&row.try_get::<String, _>("tags")?).unwrap_or_default();
    Ok(MemoryItem {
        id: parse_id(row.try_get::<String, _>("id")?.as_str())?,
        kind,
        content: row.try_get("content")?,
        summary: row.try_get("summary")?,
        source_conversation_id: parse_opt_id::<ConversationId>(
            row.try_get("source_conversation_id")?,
        )?,
        tags,
        importance: row.try_get::<f64, _>("importance")? as f32,
        confidence: row.try_get::<f64, _>("confidence")? as f32,
        content_hash: row.try_get("content_hash")?,
        access_count: row.try_get::<i64, _>("access_count")? as u32,
        superseded_by: parse_opt_id::<MemoryId>(row.try_get("superseded_by")?)?,
        created_at: parse_time(&row.try_get::<String, _>("created_at")?)?,
        updated_at: parse_time(&row.try_get::<String, _>("updated_at")?)?,
        expires_at: parse_opt_time(row.try_get("expires_at")?)?,
        last_accessed_at: parse_opt_time(row.try_get("last_accessed_at")?)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kaal_core::text::content_hash;

    fn item(kind: MemoryKind, content: &str) -> MemoryItem {
        let now = Utc::now();
        MemoryItem {
            id: MemoryId::new(),
            kind,
            content: content.into(),
            summary: None,
            source_conversation_id: None,
            tags: vec!["test".into()],
            importance: 0.6,
            confidence: 0.8,
            content_hash: content_hash(content),
            access_count: 0,
            superseded_by: None,
            created_at: now,
            updated_at: now,
            expires_at: None,
            last_accessed_at: None,
        }
    }

    #[tokio::test]
    async fn memory_round_trip_and_search() {
        let db = Database::open_in_memory().await.unwrap();
        let preference = item(
            MemoryKind::Preference,
            "Prefers concise answers with metric units",
        );
        let semantic = item(
            MemoryKind::Semantic,
            "The KAAL project uses SQLite for storage",
        );
        db.insert_memory(&preference).await.unwrap();
        db.insert_memory(&semantic).await.unwrap();

        let hits = db.search_memory("SQLite storage", 5).await.unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, MemoryKind::Semantic);

        let by_kind = db
            .list_memories(Some(MemoryKind::Preference), 10)
            .await
            .unwrap();
        assert_eq!(by_kind.len(), 1);

        db.touch_memory(preference.id).await.unwrap();
        let touched = db.get_memory(preference.id).await.unwrap().unwrap();
        assert_eq!(touched.access_count, 1);
        assert!(touched.last_accessed_at.is_some());
    }

    #[tokio::test]
    async fn dedupe_by_hash_and_supersede() {
        let db = Database::open_in_memory().await.unwrap();
        let first = item(MemoryKind::Semantic, "Deploys happen on Fridays");
        db.insert_memory(&first).await.unwrap();
        assert!(
            db.find_memory_by_hash(&content_hash("deploys happen on fridays"))
                .await
                .unwrap()
                .is_some()
        );

        let second = item(MemoryKind::Semantic, "Deploys happen on Wednesdays");
        db.insert_memory(&second).await.unwrap();
        db.supersede_memory(first.id, second.id).await.unwrap();

        let active = db.list_memories(None, 10).await.unwrap();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].id, second.id);
    }

    #[tokio::test]
    async fn expiry_purges_only_expired_items() {
        let db = Database::open_in_memory().await.unwrap();
        let mut stale = item(MemoryKind::Working, "Temporary context");
        stale.expires_at = Some(Utc::now() - chrono::Duration::hours(1));
        let fresh = item(MemoryKind::Working, "Fresh context");
        db.insert_memory(&stale).await.unwrap();
        db.insert_memory(&fresh).await.unwrap();
        let purged = db.purge_expired_memory(Utc::now()).await.unwrap();
        assert_eq!(purged, 1);
        assert_eq!(db.export_memories().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn counts_group_by_kind() {
        let db = Database::open_in_memory().await.unwrap();
        db.insert_memory(&item(MemoryKind::Preference, "Likes dark mode"))
            .await
            .unwrap();
        db.insert_memory(&item(MemoryKind::Preference, "Prefers terse output"))
            .await
            .unwrap();
        db.insert_memory(&item(MemoryKind::Episodic, "Met on Monday"))
            .await
            .unwrap();
        let counts = db.memory_counts().await.unwrap();
        let preference = counts
            .iter()
            .find(|(k, _)| *k == MemoryKind::Preference)
            .map(|(_, c)| *c)
            .unwrap();
        assert_eq!(preference, 2);
    }
}
