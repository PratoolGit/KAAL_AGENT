use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ids::*;
use crate::model::*;

/// Events emitted by the Rust core and forwarded to the UI over Tauri events.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum KaalEvent {
    ChatStarted {
        conversation_id: ConversationId,
        message_id: MessageId,
    },
    ChatDelta {
        conversation_id: ConversationId,
        message_id: MessageId,
        delta: String,
    },
    ChatReasoning {
        conversation_id: ConversationId,
        message_id: MessageId,
        delta: String,
    },
    ChatToolCall {
        conversation_id: ConversationId,
        message_id: MessageId,
        call: ToolCall,
    },
    ChatCompleted {
        conversation_id: ConversationId,
        message_id: MessageId,
        content: String,
        model: Option<String>,
        tokens_in: Option<u32>,
        tokens_out: Option<u32>,
    },
    ChatFailed {
        conversation_id: ConversationId,
        message_id: MessageId,
        error: String,
        retryable: bool,
    },
    TaskUpdated {
        task: Task,
    },
    StepUpdated {
        step: TaskStep,
    },
    ToolStarted {
        task_id: Option<TaskId>,
        tool: String,
        arguments: Value,
    },
    ToolFinished {
        task_id: Option<TaskId>,
        result: ToolResult,
    },
    ApprovalRequested {
        approval: ApprovalRequest,
    },
    MemoryChanged {
        memory_id: MemoryId,
        kind: MemoryKind,
        change: String,
    },
    McpStatus {
        server_id: McpServerId,
        name: String,
        connected: bool,
        detail: Option<String>,
    },
    IntegrationStatus {
        integration_id: IntegrationId,
        connected: bool,
        detail: Option<String>,
    },
    AutomationRun {
        job_id: AutomationId,
        run: AutomationRun,
    },
    VoiceState {
        state: String,
        detail: Option<String>,
    },
    Activity {
        level: String,
        message: String,
        at: DateTime<Utc>,
    },
    SyncStatus {
        pending: u32,
        online: bool,
        detail: Option<String>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_serialize_with_type_tag() {
        let event = KaalEvent::Activity {
            level: "info".into(),
            message: "ready".into(),
            at: Utc::now(),
        };
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["type"], "activity");
        assert_eq!(value["message"], "ready");
    }

    #[test]
    fn chat_delta_round_trips() {
        let event = KaalEvent::ChatDelta {
            conversation_id: ConversationId::new(),
            message_id: MessageId::new(),
            delta: "hello".into(),
        };
        let json = serde_json::to_string(&event).unwrap();
        let back: KaalEvent = serde_json::from_str(&json).unwrap();
        match back {
            KaalEvent::ChatDelta { delta, .. } => assert_eq!(delta, "hello"),
            _ => panic!("wrong variant"),
        }
    }
}
