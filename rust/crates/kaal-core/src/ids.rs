use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! id_type {
    ($name:ident, $prefix:literal) => {
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(pub Uuid);

        impl $name {
            pub fn new() -> Self {
                Self(Uuid::new_v4())
            }
            pub fn as_uuid(&self) -> Uuid {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}_{}", $prefix, self.0)
            }
        }

        impl FromStr for $name {
            type Err = uuid::Error;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                let raw = s.split_once('_').map(|(_, rest)| rest).unwrap_or(s);
                Ok(Self(Uuid::parse_str(raw)?))
            }
        }

        impl From<Uuid> for $name {
            fn from(value: Uuid) -> Self {
                Self(value)
            }
        }
    };
}

id_type!(ConversationId, "conv");
id_type!(MessageId, "msg");
id_type!(TaskId, "task");
id_type!(StepId, "step");
id_type!(MemoryId, "mem");
id_type!(ProviderId, "prov");
id_type!(AutomationId, "auto");
id_type!(RunId, "run");
id_type!(McpServerId, "mcp");
id_type!(IntegrationId, "intg");
id_type!(AuditId, "audit");
id_type!(ApprovalId, "appr");
id_type!(AttachmentId, "att");
id_type!(RuleId, "rule");
id_type!(SyncId, "sync");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_with_prefix() {
        let id = ConversationId::new();
        let rendered = id.to_string();
        assert!(rendered.starts_with("conv_"));
        assert_eq!(rendered.parse::<ConversationId>().unwrap(), id);
        assert_eq!(id.0.to_string().parse::<ConversationId>().unwrap(), id);
    }

    #[test]
    fn ids_are_unique() {
        assert_ne!(TaskId::new(), TaskId::new());
    }
}
