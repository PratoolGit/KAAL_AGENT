//! Provider construction from stored configuration.

use std::sync::Arc;

use kaal_core::{KaalError, ProviderConfig, ProviderKind, Result};
use kaal_security::SharedCredentialStore;

use crate::ChatProvider;
use crate::anthropic::AnthropicProvider;
use crate::gemini::GeminiProvider;
use crate::openai::OpenAiProvider;
use kaal_core::HttpTransport;

/// Builds live providers from configuration, resolving API keys from the
/// credential store at construction time so secrets never enter the database.
#[derive(Clone)]
pub struct ProviderRegistry {
    transport: Arc<dyn HttpTransport>,
    credentials: SharedCredentialStore,
}

impl ProviderRegistry {
    pub fn new(transport: Arc<dyn HttpTransport>, credentials: SharedCredentialStore) -> Self {
        Self {
            transport,
            credentials,
        }
    }

    pub fn build(&self, config: &ProviderConfig) -> Result<Arc<dyn ChatProvider>> {
        let api_key = match &config.credential_key {
            Some(key) => self.credentials.get(key)?,
            None => None,
        };
        if api_key.is_none() && config.kind.requires_api_key() {
            return Err(KaalError::Auth(format!(
                "{} has no API key configured",
                config.name
            )));
        }
        match config.kind {
            ProviderKind::Anthropic => {
                let key = api_key.ok_or_else(|| {
                    KaalError::Auth(format!("{} has no API key configured", config.name))
                })?;
                Ok(Arc::new(AnthropicProvider::new(
                    self.transport.clone(),
                    config.clone(),
                    key,
                )))
            }
            ProviderKind::Google => {
                let key = api_key.ok_or_else(|| {
                    KaalError::Auth(format!("{} has no API key configured", config.name))
                })?;
                Ok(Arc::new(GeminiProvider::new(
                    self.transport.clone(),
                    config.clone(),
                    key,
                )))
            }
            _ => Ok(Arc::new(OpenAiProvider::new(
                self.transport.clone(),
                config.clone(),
                api_key,
            ))),
        }
    }

    pub fn credentials(&self) -> &SharedCredentialStore {
        &self.credentials
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::MockTransport;
    use kaal_security::{CredentialStore, MemoryCredentialStore};

    #[tokio::test]
    async fn missing_api_key_is_reported_clearly() {
        let registry = ProviderRegistry::new(
            Arc::new(MockTransport::default()),
            Arc::new(MemoryCredentialStore::new()),
        );
        let config = ProviderConfig::new(ProviderKind::OpenAi, "OpenAI");
        let error = registry.build(&config).err().unwrap();
        assert!(matches!(error, KaalError::Auth(_)));
        assert!(error.to_string().contains("OpenAI"));
    }

    #[tokio::test]
    async fn local_endpoint_needs_no_key() {
        let registry = ProviderRegistry::new(
            Arc::new(MockTransport::default()),
            Arc::new(MemoryCredentialStore::new()),
        );
        let mut config = ProviderConfig::new(ProviderKind::Local, "LM Studio");
        config.credential_key = None;
        assert!(registry.build(&config).is_ok());
    }

    #[tokio::test]
    async fn anthropic_uses_native_dialect() {
        let store = MemoryCredentialStore::new();
        let config = ProviderConfig::new(ProviderKind::Anthropic, "Anthropic");
        store
            .set(config.credential_key.as_ref().unwrap(), "sk-ant-test")
            .unwrap();
        let registry = ProviderRegistry::new(Arc::new(MockTransport::default()), Arc::new(store));
        let provider = registry.build(&config).unwrap();
        assert_eq!(provider.kind(), ProviderKind::Anthropic);
    }
}
