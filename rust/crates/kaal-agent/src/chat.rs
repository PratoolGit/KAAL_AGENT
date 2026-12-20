//! Streaming chat turns with persistence, memory injection and extraction.

use kaal_ai::{ChatChunk, ChatOutcome, ChatProvider, ChatRequest, WireMessage};
use kaal_core::{
    AgentMode, Conversation, ConversationId, KaalEvent, Message, MessageStatus, Result, Role,
    text::derive_title,
};
use kaal_memory::MemoryStore;
use kaal_storage::Database;

use crate::EventSink;
use crate::prompt;

#[derive(Debug, Clone)]
pub struct ChatTurn {
    pub conversation_id: ConversationId,
    pub user_message: Message,
    pub assistant_message: Message,
}

#[derive(Debug, Clone)]
pub struct ChatTurnResult {
    pub turn: ChatTurn,
    pub outcome: ChatOutcome,
}

/// Execute one chat turn.
#[allow(clippy::too_many_arguments)]
pub async fn run_turn(
    provider: &dyn ChatProvider,
    model: &str,
    db: &Database,
    memory: &MemoryStore,
    events: &dyn EventSink,
    conversation_id: ConversationId,
    user_text: &str,
    sink: &mut (dyn FnMut(ChatChunk) + Send),
    memory_token_budget: usize,
) -> Result<ChatOutcome> {
    let mut conversation = db
        .get_conversation(conversation_id)
        .await?
        .ok_or_else(|| kaal_core::KaalError::NotFound("conversation".into()))?;

    let user_message = Message::new(conversation_id, Role::User, user_text);
    db.insert_message(&user_message).await?;

    if conversation.message_count == 0 {
        conversation.title = derive_title(user_text, 60);
    }
    conversation.updated_at = chrono::Utc::now();
    db.update_conversation(&conversation).await?;

    let memory_block = memory
        .context_block(user_text, memory_token_budget)
        .await
        .unwrap_or_default();
    let system = prompt::system_prompt(AgentMode::Ask, &memory_block, &[]);

    let history = db.recent_messages(conversation_id, 40).await?;
    let mut request = ChatRequest::new(model.to_string())
        .system(system)
        .streaming(true);
    request.messages = history
        .iter()
        .filter(|message| message.status != MessageStatus::Failed)
        .map(|message| WireMessage {
            role: message.role,
            content: message.content.clone(),
            tool_calls: Vec::new(),
            tool_call_id: None,
            images: Vec::new(),
        })
        .collect();

    let mut assistant = Message::new(conversation_id, Role::Assistant, "");
    assistant.model = Some(model.to_string());
    assistant.status = MessageStatus::Streaming;
    db.insert_message(&assistant).await?;
    events.emit(KaalEvent::ChatStarted {
        conversation_id,
        message_id: assistant.id,
    });

    let mut content = String::new();
    let mut reasoning = String::new();
    let result = {
        let assistant_id = assistant.id;
        provider
            .stream(request, &mut |chunk| {
                match &chunk {
                    ChatChunk::Delta(text) => {
                        content.push_str(text);
                        events.emit(KaalEvent::ChatDelta {
                            conversation_id,
                            message_id: assistant_id,
                            delta: text.clone(),
                        });
                    }
                    ChatChunk::Reasoning(text) => {
                        reasoning.push_str(text);
                        events.emit(KaalEvent::ChatReasoning {
                            conversation_id,
                            message_id: assistant_id,
                            delta: text.clone(),
                        });
                    }
                    _ => {}
                }
                sink(chunk);
            })
            .await
    };

    match result {
        Ok(outcome) => {
            assistant.content = outcome.content.clone();
            assistant.reasoning = outcome.reasoning.clone();
            assistant.tokens_in = Some(outcome.usage.input_tokens);
            assistant.tokens_out = Some(outcome.usage.output_tokens);
            assistant.status = MessageStatus::Complete;
            db.update_message(&assistant).await?;
            db.touch_conversation(conversation_id).await?;
            events.emit(KaalEvent::ChatCompleted {
                conversation_id,
                message_id: assistant.id,
                content: outcome.content.clone(),
                model: Some(outcome.model.clone()),
                tokens_in: Some(outcome.usage.input_tokens),
                tokens_out: Some(outcome.usage.output_tokens),
            });

            // Memory extraction is best-effort and never blocks the answer.
            let _ = memory
                .extract_and_store(std::slice::from_ref(&user_message), Some(conversation_id))
                .await;

            Ok(outcome)
        }
        Err(error) => {
            assistant.status = MessageStatus::Failed;
            assistant.error = Some(kaal_core::text::redact_secrets(&error.to_string()));
            assistant.content = content;
            assistant.reasoning = (!reasoning.is_empty()).then_some(reasoning);
            db.update_message(&assistant).await?;
            events.emit(KaalEvent::ChatFailed {
                conversation_id,
                message_id: assistant.id,
                error: kaal_core::text::redact_secrets(&error.to_string()),
                retryable: error.retryable(),
            });
            Err(error)
        }
    }
}

/// Create a conversation with a derived title.
pub async fn create_conversation(db: &Database, title: &str) -> Result<Conversation> {
    let conversation = Conversation::new(if title.trim().is_empty() {
        "New conversation".to_string()
    } else {
        derive_title(title, 60)
    });
    db.create_conversation(&conversation).await?;
    Ok(conversation)
}
