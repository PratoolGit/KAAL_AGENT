//! Conversation and message persistence, including full-text search.

use kaal_core::{
    Conversation, ConversationId, KaalError, Message, MessageId, MessageStatus, ProviderId, Result,
    Role, ToolCall,
};
use sqlx::Row;

use crate::db::{Database, now, parse_id, parse_opt_id, parse_time};

pub fn fts_query(raw: &str) -> String {
    let terms: Vec<String> = raw
        .split_whitespace()
        .map(|t| {
            t.chars()
                .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
                .collect::<String>()
        })
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{t}\""))
        .collect();
    terms.join(" AND ")
}

impl Database {
    pub async fn create_conversation(&self, conversation: &Conversation) -> Result<()> {
        sqlx::query(
            "INSERT INTO conversations (id, title, model, pinned, archived, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(conversation.id.as_uuid().to_string())
        .bind(&conversation.title)
        .bind(&conversation.model)
        .bind(conversation.pinned as i64)
        .bind(conversation.archived as i64)
        .bind(conversation.created_at.to_rfc3339())
        .bind(conversation.updated_at.to_rfc3339())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn get_conversation(&self, id: ConversationId) -> Result<Option<Conversation>> {
        let row = sqlx::query(
            "SELECT c.*, (SELECT count(*) FROM messages m WHERE m.conversation_id = c.id) AS message_count \
             FROM conversations c WHERE c.id = ?",
        )
        .bind(id.as_uuid().to_string())
        .fetch_optional(self.pool())
        .await?;
        row.map(|row| conversation_from_row(&row)).transpose()
    }

    pub async fn list_conversations(
        &self,
        include_archived: bool,
        limit: i64,
    ) -> Result<Vec<Conversation>> {
        let rows = sqlx::query(
            "SELECT c.*, (SELECT count(*) FROM messages m WHERE m.conversation_id = c.id) AS message_count \
             FROM conversations c WHERE (? = 1 OR c.archived = 0) \
             ORDER BY c.pinned DESC, c.updated_at DESC LIMIT ?",
        )
        .bind(include_archived as i64)
        .bind(limit)
        .fetch_all(self.pool())
        .await?;
        rows.iter().map(conversation_from_row).collect()
    }

    pub async fn update_conversation(&self, conversation: &Conversation) -> Result<()> {
        let result = sqlx::query(
            "UPDATE conversations SET title = ?, model = ?, pinned = ?, archived = ?, updated_at = ? WHERE id = ?",
        )
        .bind(&conversation.title)
        .bind(&conversation.model)
        .bind(conversation.pinned as i64)
        .bind(conversation.archived as i64)
        .bind(conversation.updated_at.to_rfc3339())
        .bind(conversation.id.as_uuid().to_string())
        .execute(self.pool())
        .await?;
        if result.rows_affected() == 0 {
            return Err(KaalError::NotFound("conversation".into()));
        }
        Ok(())
    }

    pub async fn touch_conversation(&self, id: ConversationId) -> Result<()> {
        sqlx::query("UPDATE conversations SET updated_at = ? WHERE id = ?")
            .bind(now())
            .bind(id.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn delete_conversation(&self, id: ConversationId) -> Result<()> {
        sqlx::query("DELETE FROM conversations WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn insert_message(&self, message: &Message) -> Result<()> {
        sqlx::query(
            "INSERT INTO messages (id, conversation_id, role, content, reasoning, tool_calls, tool_call_id, \
             attachments, model, provider_id, tokens_in, tokens_out, status, error, created_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(message.id.as_uuid().to_string())
        .bind(message.conversation_id.as_uuid().to_string())
        .bind(message.role.as_str())
        .bind(&message.content)
        .bind(&message.reasoning)
        .bind(serde_json::to_string(&message.tool_calls)?)
        .bind(&message.tool_call_id)
        .bind(serde_json::to_string(&message.attachments)?)
        .bind(&message.model)
        .bind(message.provider_id.map(|p| p.as_uuid().to_string()))
        .bind(message.tokens_in.map(|t| t as i64))
        .bind(message.tokens_out.map(|t| t as i64))
        .bind(message.status.as_str())
        .bind(&message.error)
        .bind(message.created_at.to_rfc3339())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn update_message(&self, message: &Message) -> Result<()> {
        sqlx::query(
            "UPDATE messages SET content = ?, reasoning = ?, tokens_in = ?, tokens_out = ?, \
             status = ?, error = ?, model = ? WHERE id = ?",
        )
        .bind(&message.content)
        .bind(&message.reasoning)
        .bind(message.tokens_in.map(|t| t as i64))
        .bind(message.tokens_out.map(|t| t as i64))
        .bind(message.status.as_str())
        .bind(&message.error)
        .bind(&message.model)
        .bind(message.id.as_uuid().to_string())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn delete_message(&self, id: MessageId) -> Result<()> {
        sqlx::query("DELETE FROM messages WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn list_messages(
        &self,
        conversation_id: ConversationId,
        limit: i64,
    ) -> Result<Vec<Message>> {
        let rows = sqlx::query(
            "SELECT * FROM messages WHERE conversation_id = ? ORDER BY created_at ASC LIMIT ?",
        )
        .bind(conversation_id.as_uuid().to_string())
        .bind(limit)
        .fetch_all(self.pool())
        .await?;
        rows.iter().map(message_from_row).collect()
    }

    /// Newest `limit` messages in chronological order — the slice sent to a model.
    pub async fn recent_messages(
        &self,
        conversation_id: ConversationId,
        limit: i64,
    ) -> Result<Vec<Message>> {
        let rows = sqlx::query(
            "SELECT * FROM (SELECT * FROM messages WHERE conversation_id = ? \
             ORDER BY created_at DESC LIMIT ?) ORDER BY created_at ASC",
        )
        .bind(conversation_id.as_uuid().to_string())
        .bind(limit)
        .fetch_all(self.pool())
        .await?;
        rows.iter().map(message_from_row).collect()
    }

    pub async fn search_messages(&self, query: &str, limit: i64) -> Result<Vec<Message>> {
        let fts = fts_query(query);
        if fts.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query(
            "SELECT m.* FROM messages_fts f JOIN messages m ON m.id = f.message_id \
             WHERE messages_fts MATCH ? ORDER BY bm25(messages_fts) LIMIT ?",
        )
        .bind(fts)
        .bind(limit)
        .fetch_all(self.pool())
        .await
        .map_err(|e| KaalError::Storage(format!("search failed: {e}")))?;
        rows.iter().map(message_from_row).collect()
    }

    pub async fn message_count(&self, conversation_id: ConversationId) -> Result<i64> {
        let (count,): (i64,) =
            sqlx::query_as("SELECT count(*) FROM messages WHERE conversation_id = ?")
                .bind(conversation_id.as_uuid().to_string())
                .fetch_one(self.pool())
                .await?;
        Ok(count)
    }

    pub async fn count_conversations(&self) -> Result<i64> {
        let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM conversations")
            .fetch_one(self.pool())
            .await?;
        Ok(count)
    }
}

fn conversation_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<Conversation> {
    Ok(Conversation {
        id: parse_id(row.try_get::<String, _>("id")?.as_str())?,
        title: row.try_get("title")?,
        model: row.try_get("model")?,
        pinned: row.try_get::<i64, _>("pinned")? != 0,
        archived: row.try_get::<i64, _>("archived")? != 0,
        message_count: row.try_get::<i64, _>("message_count").unwrap_or(0) as u32,
        created_at: parse_time(&row.try_get::<String, _>("created_at")?)?,
        updated_at: parse_time(&row.try_get::<String, _>("updated_at")?)?,
    })
}

fn message_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<Message> {
    let tool_calls: Vec<ToolCall> =
        serde_json::from_str(&row.try_get::<String, _>("tool_calls")?).unwrap_or_default();
    let attachments =
        serde_json::from_str(&row.try_get::<String, _>("attachments")?).unwrap_or_default();
    Ok(Message {
        id: parse_id(row.try_get::<String, _>("id")?.as_str())?,
        conversation_id: parse_id(row.try_get::<String, _>("conversation_id")?.as_str())?,
        role: Role::parse(&row.try_get::<String, _>("role")?),
        content: row.try_get("content")?,
        reasoning: row.try_get("reasoning")?,
        tool_calls,
        tool_call_id: row.try_get("tool_call_id")?,
        attachments,
        model: row.try_get("model")?,
        provider_id: parse_opt_id::<ProviderId>(row.try_get("provider_id")?)?,
        tokens_in: row
            .try_get::<Option<i64>, _>("tokens_in")?
            .map(|v| v as u32),
        tokens_out: row
            .try_get::<Option<i64>, _>("tokens_out")?
            .map(|v| v as u32),
        status: MessageStatus::parse(&row.try_get::<String, _>("status")?),
        error: row.try_get("error")?,
        created_at: parse_time(&row.try_get::<String, _>("created_at")?)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn conversations_and_messages_round_trip() {
        let db = Database::open_in_memory().await.unwrap();
        let conversation = Conversation::new("Trip planning");
        db.create_conversation(&conversation).await.unwrap();

        let mut user = Message::new(conversation.id, Role::User, "Plan a trip to Kyoto");
        db.insert_message(&user).await.unwrap();
        let mut assistant = Message::new(conversation.id, Role::Assistant, "Here is a plan");
        assistant.model = Some("test-model".into());
        assistant.tokens_out = Some(42);
        db.insert_message(&assistant).await.unwrap();

        let messages = db.list_messages(conversation.id, 10).await.unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[1].content, "Here is a plan");
        assert_eq!(messages[1].tokens_out, Some(42));

        let loaded = db.get_conversation(conversation.id).await.unwrap().unwrap();
        assert_eq!(loaded.message_count, 2);

        user.content = "Plan a trip to Kyoto in April".into();
        user.status = MessageStatus::Complete;
        db.update_message(&user).await.unwrap();

        let recent = db.recent_messages(conversation.id, 1).await.unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].content, "Here is a plan");
    }

    #[tokio::test]
    async fn full_text_search_finds_messages() {
        let db = Database::open_in_memory().await.unwrap();
        let conversation = Conversation::new("Notes");
        db.create_conversation(&conversation).await.unwrap();
        db.insert_message(&Message::new(
            conversation.id,
            Role::User,
            "The deployment pipeline uses SQLite migrations",
        ))
        .await
        .unwrap();
        db.insert_message(&Message::new(
            conversation.id,
            Role::User,
            "Unrelated content about gardening",
        ))
        .await
        .unwrap();

        let hits = db.search_messages("migrations", 10).await.unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].content.contains("SQLite"));
        assert!(db.search_messages("   ", 10).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn deleting_conversation_cascades_messages() {
        let db = Database::open_in_memory().await.unwrap();
        let conversation = Conversation::new("Temp");
        db.create_conversation(&conversation).await.unwrap();
        db.insert_message(&Message::new(conversation.id, Role::User, "hello"))
            .await
            .unwrap();
        db.delete_conversation(conversation.id).await.unwrap();
        assert_eq!(db.message_count(conversation.id).await.unwrap(), 0);
        assert!(
            db.get_conversation(conversation.id)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn fts_query_quotes_terms() {
        assert_eq!(fts_query("hello world"), "\"hello\" AND \"world\"");
        assert_eq!(fts_query("a*b c"), "\"ab\" AND \"c\"");
    }
}
