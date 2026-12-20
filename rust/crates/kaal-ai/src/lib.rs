//! Provider-independent AI engine.
//!
//! Every provider speaks the same `ChatProvider` trait, so the router, agent
//! loop and UI never depend on a specific vendor. Streaming, tool calling,
//! discovery and health checks are implemented per dialect and tested against
//! deterministic HTTP doubles.

pub mod anthropic;
pub mod catalog;
pub mod errors;
pub mod gemini;
pub mod openai;
pub mod registry;
pub mod retry;
pub mod sse;
pub mod testing;
pub mod types;

use async_trait::async_trait;
use kaal_core::{ProviderConfig, ProviderId, ProviderKind, Result};

pub use anthropic::AnthropicProvider;
pub use gemini::GeminiProvider;
pub use openai::OpenAiProvider;
pub use registry::ProviderRegistry;
pub use retry::{RetryPolicy, with_retry};
pub use types::{
    ChatChunk, ChatOutcome, ChatRequest, DiscoveredModel, ProviderHealth, ToolSchema, Usage,
    WireMessage,
};

/// A streaming chat provider.
///
/// `sink` receives incremental deltas; the returned outcome is the complete
/// message including accumulated tool calls and token usage. Implementations
/// must never emit a tool call they did not receive from the provider.
#[async_trait]
pub trait ChatProvider: Send + Sync {
    fn provider_id(&self) -> ProviderId;
    fn kind(&self) -> ProviderKind;
    fn config(&self) -> &ProviderConfig;

    async fn complete(&self, request: ChatRequest) -> Result<ChatOutcome>;

    async fn stream(
        &self,
        request: ChatRequest,
        sink: &mut (dyn FnMut(ChatChunk) + Send),
    ) -> Result<ChatOutcome>;

    async fn discover_models(&self) -> Result<Vec<DiscoveredModel>>;

    async fn health(&self) -> Result<ProviderHealth>;
}
