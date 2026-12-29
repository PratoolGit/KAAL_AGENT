//! Five-category long-term memory.
//!
//! - **Working**: short-lived context for the current task.
//! - **Episodic**: what happened, when.
//! - **Semantic**: durable facts about the user and their world.
//! - **Preference**: how the user wants things done.
//! - **Procedural**: reusable how-to knowledge.
//!
//! Storage is SQLite with FTS5; retrieval blends relevance, importance,
//! recency and access frequency, and never injects more than a token budget.

use std::sync::Arc;

use chrono::{Duration, Utc};
use kaal_core::{
    ConversationId, KaalError, MemoryId, MemoryItem, MemoryKind, Message, Result, Role,
    text::{approx_tokens, content_hash, normalize_whitespace, redact_secrets, truncate_chars},
};
use kaal_storage::Database;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};

static PREFERENCE_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(i (?:really )?(?:prefer|like|love|hate|dislike)|i(?:'d| would) rather|always use|never use|please always|please never|call me)\b")
        .expect("valid regex")
});
static SEMANTIC_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(my name is|i work (?:at|for)|i live in|i'?m based in|my (?:email|timezone|pronouns|birthday|job|role) is|my (?:wife|husband|partner|son|daughter|dog|cat))\b")
        .expect("valid regex")
});
static PROCEDURAL_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(to (?:do|build|run|deploy|set up|install|fix)|the (?:command|steps?|process|workflow) (?:is|are)|first,? then)\b")
        .expect("valid regex")
});
static EPISODIC_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(today|yesterday|last (?:week|month|night)|this morning|i (?:went|met|finished|started|shipped|booked|sent))\b")
        .expect("valid regex")
});

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryCandidate {
    pub kind: MemoryKind,
    pub content: String,
    pub importance: f32,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetrievedMemory {
    pub item: MemoryItem,
    pub score: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictOutcome {
    /// No similar memory exists; store the new item.
    New,
    /// Identical content already stored; refresh instead of duplicating.
    Duplicate,
    /// A newer value contradicts an older one; the older is superseded.
    Supersede,
}

pub struct MemoryStore {
    db: Arc<Database>,
}

impl MemoryStore {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db }
    }

    pub fn database(&self) -> &Arc<Database> {
        &self.db
    }

    /// Store a memory, de-duplicating and resolving conflicts.
    pub async fn remember(
        &self,
        kind: MemoryKind,
        content: &str,
        tags: Vec<String>,
        importance: f32,
        source_conversation: Option<ConversationId>,
    ) -> Result<MemoryItem> {
        let redacted = redact_secrets(content);
        let content = normalize_whitespace(&redacted);
        if content.is_empty() {
            return Err(KaalError::InvalidInput("memory content is empty".into()));
        }
        let hash = content_hash(&content);
        if let Some(existing) = self.db.find_memory_by_hash(&hash).await? {
            let mut refreshed = existing.clone();
            refreshed.importance = existing.importance.max(importance);
            refreshed.updated_at = Utc::now();
            self.db.update_memory(&refreshed).await?;
            return Ok(refreshed);
        }

        let now = Utc::now();
        let item = MemoryItem {
            id: MemoryId::new(),
            kind,
            content: content.clone(),
            summary: Some(truncate_chars(&content, 160)),
            source_conversation_id: source_conversation,
            tags,
            importance: importance.clamp(0.0, 1.0),
            confidence: 0.8,
            content_hash: hash,
            access_count: 0,
            superseded_by: None,
            created_at: now,
            updated_at: now,
            expires_at: kind
                .default_ttl_hours()
                .map(|hours| now + Duration::hours(hours)),
            last_accessed_at: None,
        };
        self.db.insert_memory(&item).await?;
        self.resolve_conflicts(&item).await?;
        Ok(item)
    }

    /// Supersede near-duplicate memories of the same kind that state a
    /// different value (e.g. "prefers dark mode" → "prefers light mode").
    async fn resolve_conflicts(&self, new_item: &MemoryItem) -> Result<()> {
        if !matches!(
            new_item.kind,
            MemoryKind::Preference | MemoryKind::Semantic | MemoryKind::Procedural
        ) {
            return Ok(());
        }
        let existing = self.db.list_memories(Some(new_item.kind), 200).await?;
        for other in existing {
            if other.id == new_item.id || other.content_hash == new_item.content_hash {
                continue;
            }
            let similarity = token_similarity(&other.content, &new_item.content);
            if similarity >= 0.6 {
                self.db.supersede_memory(other.id, new_item.id).await?;
                tracing::info!(
                    old = %other.id,
                    new = %new_item.id,
                    similarity,
                    "superseded conflicting memory"
                );
            }
        }
        Ok(())
    }

    /// Relevance-ranked retrieval constrained by a token budget.
    pub async fn retrieve(
        &self,
        query: &str,
        limit: usize,
        token_budget: usize,
    ) -> Result<Vec<RetrievedMemory>> {
        let mut hits = self.db.search_memory(query, limit as i64 * 3).await?;
        if hits.is_empty() {
            // Fall back to the most important durable memories so the assistant
            // still knows stable preferences when nothing matches the query.
            hits = self.db.list_memories(None, 40).await?;
        }
        let now = Utc::now();
        let mut scored = hits
            .into_iter()
            .map(|item| {
                let age_days = (now - item.updated_at).num_days().max(0) as f32;
                let recency = 1.0 / (1.0 + age_days / 30.0);
                let usage = (item.access_count as f32 / 10.0).min(1.0);
                let score = item.importance * 0.5
                    + recency * 0.25
                    + usage * 0.1
                    + kind_weight(item.kind) * 0.15;
                RetrievedMemory { item, score }
            })
            .collect::<Vec<_>>();
        scored.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let mut budget = token_budget;
        let mut selected = Vec::new();
        for memory in scored {
            let cost = approx_tokens(&memory.item.content) + 8;
            if cost > budget {
                continue;
            }
            budget -= cost;
            self.db.touch_memory(memory.item.id).await?;
            selected.push(memory);
        }
        Ok(selected)
    }

    /// Formatted block injected into the system prompt.
    pub async fn context_block(&self, query: &str, token_budget: usize) -> Result<String> {
        let memories = self.retrieve(query, 12, token_budget).await?;
        if memories.is_empty() {
            return Ok(String::new());
        }
        let mut out = String::from(
            "Relevant long-term memory (user-controlled, may be edited in Settings):\n",
        );
        for memory in &memories {
            out.push_str(&format!(
                "- [{}] {} (confidence {:.1})\n",
                memory.item.kind.as_str(),
                memory.item.content,
                memory.item.confidence
            ));
        }
        Ok(out)
    }

    /// Extract durable memories from a conversation turn using conservative
    /// heuristics; nothing is invented that the user did not say.
    pub fn extract(messages: &[Message]) -> Vec<MemoryCandidate> {
        let mut candidates: Vec<MemoryCandidate> = Vec::new();
        for message in messages {
            if message.role != Role::User {
                continue;
            }
            let redacted_message = redact_secrets(&message.content);
            for sentence in split_sentences(&redacted_message) {
                let trimmed = sentence.trim();
                if trimmed.chars().count() < 8 || trimmed.chars().count() > 400 {
                    continue;
                }
                let (kind, importance) = if PREFERENCE_RE.is_match(trimmed) {
                    (MemoryKind::Preference, 0.8)
                } else if SEMANTIC_RE.is_match(trimmed) {
                    (MemoryKind::Semantic, 0.75)
                } else if PROCEDURAL_RE.is_match(trimmed) {
                    (MemoryKind::Procedural, 0.6)
                } else if EPISODIC_RE.is_match(trimmed) {
                    (MemoryKind::Episodic, 0.45)
                } else {
                    continue;
                };
                let hash = content_hash(trimmed);
                if candidates.iter().any(|c| content_hash(&c.content) == hash) {
                    continue;
                }
                candidates.push(MemoryCandidate {
                    kind,
                    content: trimmed.to_string(),
                    importance,
                    confidence: 0.75,
                });
            }
        }
        candidates
    }

    /// Persist extracted candidates, returning what was actually stored.
    pub async fn extract_and_store(
        &self,
        messages: &[Message],
        source_conversation: Option<ConversationId>,
    ) -> Result<Vec<MemoryItem>> {
        let mut stored = Vec::new();
        for candidate in Self::extract(messages) {
            let item = self
                .remember(
                    candidate.kind,
                    &candidate.content,
                    vec!["extracted".into()],
                    candidate.importance,
                    source_conversation,
                )
                .await?;
            stored.push(item);
        }
        Ok(stored)
    }

    pub async fn forget(&self, id: MemoryId) -> Result<()> {
        self.db.delete_memory(id).await
    }

    pub async fn purge_expired(&self) -> Result<u64> {
        self.db.purge_expired_memory(Utc::now()).await
    }

    pub async fn export_json(&self) -> Result<String> {
        let items = self.db.export_memories().await?;
        serde_json::to_string_pretty(&items).map_err(Into::into)
    }

    pub async fn delete_all(&self) -> Result<u64> {
        self.db.delete_all_memories().await
    }

    pub async fn counts(&self) -> Result<Vec<(MemoryKind, i64)>> {
        self.db.memory_counts().await
    }
}

fn kind_weight(kind: MemoryKind) -> f32 {
    match kind {
        MemoryKind::Preference => 1.0,
        MemoryKind::Semantic => 0.9,
        MemoryKind::Procedural => 0.8,
        MemoryKind::Episodic => 0.5,
        MemoryKind::Working => 0.3,
    }
}

fn split_sentences(text: &str) -> Vec<String> {
    text.split(['.', '!', '?', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Overlap coefficient over significant tokens. Short memories that share a
/// subject but differ in value ("prefers dark mode" / "prefers light mode")
/// score high, which is exactly what conflict resolution needs.
pub fn token_similarity(a: &str, b: &str) -> f32 {
    let tokens = |text: &str| -> std::collections::BTreeSet<String> {
        text.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| t.len() > 2)
            .map(str::to_string)
            .collect()
    };
    let left = tokens(a);
    let right = tokens(b);
    if left.len() < 3 || right.len() < 3 {
        return 0.0;
    }
    let intersection = left.intersection(&right).count() as f32;
    let smaller = left.len().min(right.len()) as f32;
    intersection / smaller
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn store() -> MemoryStore {
        MemoryStore::new(Arc::new(Database::open_in_memory().await.unwrap()))
    }

    fn message(role: Role, content: &str) -> Message {
        Message::new(ConversationId::new(), role, content)
    }

    #[tokio::test]
    async fn remembers_and_dedupes() {
        let store = store().await;
        let first = store
            .remember(
                MemoryKind::Preference,
                "Prefers concise answers",
                vec![],
                0.8,
                None,
            )
            .await
            .unwrap();
        let second = store
            .remember(
                MemoryKind::Preference,
                "prefers   concise answers",
                vec![],
                0.9,
                None,
            )
            .await
            .unwrap();
        assert_eq!(first.id, second.id);
        assert_eq!(store.counts().await.unwrap()[0].1, 1);
    }

    #[tokio::test]
    async fn conflicting_preference_supersedes_old_value() {
        let store = store().await;
        store
            .remember(
                MemoryKind::Preference,
                "Prefers dark mode in the editor",
                vec![],
                0.8,
                None,
            )
            .await
            .unwrap();
        store
            .remember(
                MemoryKind::Preference,
                "Prefers light mode in the editor",
                vec![],
                0.8,
                None,
            )
            .await
            .unwrap();
        let active = store
            .db
            .list_memories(Some(MemoryKind::Preference), 10)
            .await
            .unwrap();
        assert_eq!(active.len(), 1);
        assert!(active[0].content.contains("light"));
    }

    #[tokio::test]
    async fn extraction_finds_preferences_facts_and_procedures() {
        let messages = vec![message(
            Role::User,
            "I prefer metric units. My name is Ada and I work at Analytical Engines. \
             To deploy, run npm run release. Today I shipped the installer.",
        )];
        let candidates = MemoryStore::extract(&messages);
        let kinds: Vec<MemoryKind> = candidates.iter().map(|c| c.kind).collect();
        assert!(kinds.contains(&MemoryKind::Preference));
        assert!(kinds.contains(&MemoryKind::Semantic));
        assert!(kinds.contains(&MemoryKind::Procedural));
        assert!(kinds.contains(&MemoryKind::Episodic));
    }

    #[tokio::test]
    async fn extraction_ignores_assistant_text_and_small_talk() {
        let messages = vec![
            message(Role::Assistant, "I prefer to answer concisely."),
            message(Role::User, "hello"),
        ];
        assert!(MemoryStore::extract(&messages).is_empty());
    }

    #[tokio::test]
    async fn retrieval_ranks_preferences_and_respects_budget() {
        let store = store().await;
        store
            .remember(
                MemoryKind::Semantic,
                "Uses Rust for all backend services",
                vec![],
                0.7,
                None,
            )
            .await
            .unwrap();
        store
            .remember(
                MemoryKind::Preference,
                "Prefers Rust code with minimal dependencies",
                vec![],
                0.9,
                None,
            )
            .await
            .unwrap();
        store
            .remember(
                MemoryKind::Episodic,
                "Yesterday debugged a Rust lifetime error",
                vec![],
                0.4,
                None,
            )
            .await
            .unwrap();
        let hits = store.retrieve("Rust", 5, 500).await.unwrap();
        assert!(!hits.is_empty());
        assert!(hits.iter().any(|h| h.item.kind == MemoryKind::Preference));
        let small = store.retrieve("Rust", 5, 10).await.unwrap();
        assert!(small.len() <= 1);
    }

    #[tokio::test]
    async fn context_block_is_empty_without_memories() {
        let store = store().await;
        assert!(
            store
                .context_block("anything", 500)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn expiry_and_export() {
        let store = store().await;
        store
            .remember(
                MemoryKind::Working,
                "Current task: write docs",
                vec![],
                0.3,
                None,
            )
            .await
            .unwrap();
        let exported = store.export_json().await.unwrap();
        assert!(exported.contains("write docs"));
        assert_eq!(store.delete_all().await.unwrap(), 1);
        assert!(store.export_json().await.unwrap().contains("[]"));
    }

    #[tokio::test]
    async fn empty_content_is_rejected() {
        let store = store().await;
        assert!(
            store
                .remember(MemoryKind::Semantic, "   ", vec![], 0.5, None)
                .await
                .is_err()
        );
    }

    #[test]
    fn similarity_detects_contradictions() {
        assert!(token_similarity("prefers dark mode", "prefers light mode") > 0.5);
        assert!(token_similarity("completely different topic", "unrelated statement") < 0.2);
    }

    #[tokio::test]
    async fn secrets_are_redacted_before_storage() {
        let store = store().await;
        let secret = "sk-abcdefghijklmnopqrstuvwxyz1234";
        let item = store
            .remember(
                MemoryKind::Semantic,
                &format!("My API key is {secret}"),
                vec![],
                0.7,
                None,
            )
            .await
            .unwrap();
        assert!(!item.content.contains(secret));
        assert!(item.content.contains("[REDACTED]"));

        let stored = store.db.list_memories(None, 10).await.unwrap();
        assert_eq!(stored.len(), 1);
        assert!(!stored[0].content.contains(secret));
        assert!(stored[0].content.contains("[REDACTED]"));

        let db_url = "postgres://admin:supersecretpw@db.internal:5432/app";
        let candidates = MemoryStore::extract(&[message(
            Role::User,
            &format!("I prefer connecting to {db_url}"),
        )]);
        assert_eq!(candidates.len(), 1);
        assert!(!candidates[0].content.contains("supersecretpw"));
        assert!(candidates[0].content.contains("[REDACTED]"));

        let pem = "My name is Ada and my key is\n-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEAsecret\n-----END RSA PRIVATE KEY-----";
        let pem_candidates = MemoryStore::extract(&[message(Role::User, pem)]);
        for candidate in &pem_candidates {
            assert!(!candidate.content.contains("MIIEowIBAAKCAQEAsecret"));
            assert!(!candidate.content.contains("BEGIN RSA PRIVATE KEY"));
        }
    }
}
