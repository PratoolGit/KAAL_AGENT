//! Multi-model collaboration: parallel analysis, criticism and judge synthesis.
//!
//! Expensive by design, so it only runs when the caller decides the request
//! justifies it (long or high-stakes work) and the user enabled it.

use std::sync::Arc;

use kaal_ai::{ChatOutcome, ChatProvider, ChatRequest, WireMessage};
use kaal_core::{KaalError, Result, Role};
use serde::{Deserialize, Serialize};

use crate::router::{TaskKind, TaskProfile};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CollaborationConfig {
    pub enabled: bool,
    pub max_parallel: usize,
    /// Requests shorter than this many characters are never escalated.
    pub min_prompt_chars: usize,
    pub require_task_kinds: Vec<TaskKind>,
}

impl Default for CollaborationConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_parallel: 3,
            min_prompt_chars: 400,
            require_task_kinds: vec![TaskKind::Reasoning, TaskKind::Planning, TaskKind::Coding],
        }
    }
}

#[derive(Clone)]
pub struct Participant {
    pub provider: Arc<dyn ChatProvider>,
    pub model_id: String,
}

#[derive(Debug, Clone)]
pub struct Analysis {
    pub model_id: String,
    pub content: String,
}

pub struct Orchestrator {
    pub config: CollaborationConfig,
}

impl Orchestrator {
    pub fn new(config: CollaborationConfig) -> Self {
        Self { config }
    }

    /// Decide whether multi-model work is justified for this request.
    pub fn should_collaborate(&self, profile: &TaskProfile, prompt: &str) -> bool {
        self.config.enabled
            && prompt.chars().count() >= self.config.min_prompt_chars
            && self.config.require_task_kinds.contains(&profile.kind)
    }

    /// Ask each participant independently. Failures are reported per model and
    /// never abort the whole analysis.
    pub async fn parallel_analysis(
        &self,
        participants: &[Participant],
        request: &ChatRequest,
    ) -> Vec<(String, Result<ChatOutcome>)> {
        let selected = participants
            .iter()
            .take(self.config.max_parallel.max(1))
            .cloned()
            .collect::<Vec<_>>();
        let mut handles = Vec::new();
        for participant in selected {
            let request = request.clone();
            handles.push(tokio::spawn(async move {
                let result = participant.provider.complete(request).await;
                (participant.model_id, result)
            }));
        }
        let mut results = Vec::new();
        for handle in handles {
            match handle.await {
                Ok(pair) => results.push(pair),
                Err(error) => results.push((
                    "unknown".to_string(),
                    Err(KaalError::Internal(format!(
                        "analysis task failed: {error}"
                    ))),
                )),
            }
        }
        results
    }

    /// Ask a critic to review a draft answer before it reaches the user.
    pub async fn critique(
        &self,
        critic: &Participant,
        request: &ChatRequest,
        draft: &str,
    ) -> Result<String> {
        let prompt = format!(
            "Review the draft answer below against the user's request.\n\
             List concrete errors, missing facts and unsafe assumptions. \
             If it is correct, reply exactly `OK`.\n\n\
             User request:\n{}\n\nDraft answer:\n{}",
            request
                .messages
                .last()
                .map(|m| m.content.as_str())
                .unwrap_or_default(),
            draft
        );
        let outcome = critic
            .provider
            .complete(
                ChatRequest::new(critic.model_id.clone())
                    .system("You are a strict reviewer. Be concise and specific.")
                    .message(WireMessage::text(Role::User, prompt)),
            )
            .await?;
        Ok(outcome.content)
    }

    /// Merge independent analyses into one answer with an explicit judge.
    pub async fn synthesise(
        &self,
        judge: &Participant,
        request: &ChatRequest,
        analyses: &[Analysis],
    ) -> Result<ChatOutcome> {
        if analyses.is_empty() {
            return Err(KaalError::InvalidInput(
                "no analyses were produced to synthesise".into(),
            ));
        }
        let mut prompt = String::from(
            "You are the judge. Several models answered the user request independently.\n\
             Produce the single best answer: keep correct details, discard errors, \
             and do not mention that multiple models were used.\n\nUser request:\n",
        );
        prompt.push_str(
            request
                .messages
                .last()
                .map(|m| m.content.as_str())
                .unwrap_or_default(),
        );
        prompt.push_str("\n\n");
        for analysis in analyses {
            prompt.push_str(&format!(
                "--- answer from {} ---\n{}\n\n",
                analysis.model_id, analysis.content
            ));
        }
        judge
            .provider
            .complete(
                ChatRequest::new(judge.model_id.clone())
                    .system("Synthesise the best final answer.")
                    .message(WireMessage::text(Role::User, prompt)),
            )
            .await
    }

    /// Full pipeline: parallel analysis, then judge synthesis.
    pub async fn collaborate(
        &self,
        participants: &[Participant],
        judge: &Participant,
        request: &ChatRequest,
    ) -> Result<(ChatOutcome, Vec<Analysis>)> {
        let results = self.parallel_analysis(participants, request).await;
        let analyses = results
            .into_iter()
            .filter_map(|(model_id, result)| match result {
                Ok(outcome) if !outcome.content.trim().is_empty() => Some(Analysis {
                    model_id,
                    content: outcome.content,
                }),
                Ok(_) => None,
                Err(error) => {
                    tracing::warn!(%model_id, error = %kaal_core::Redacted(&error), "analysis failed");
                    None
                }
            })
            .collect::<Vec<_>>();
        if analyses.len() < 2 {
            // Not enough signal to justify a synthesis pass.
            let only = analyses
                .into_iter()
                .next()
                .ok_or_else(|| KaalError::Provider("all parallel analyses failed".into()))?;
            let outcome = ChatOutcome::text(only.model_id.clone(), only.content.clone());
            return Ok((outcome, vec![only]));
        }
        let synthesis = self.synthesise(judge, request, &analyses).await?;
        Ok((synthesis, analyses))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use kaal_ai::{ChatChunk, DiscoveredModel, ProviderHealth};
    use kaal_core::{ProviderConfig, ProviderId, ProviderKind};
    use parking_lot::Mutex;

    struct FakeProvider {
        config: ProviderConfig,
        reply: String,
        fail: bool,
        seen: Arc<Mutex<Vec<ChatRequest>>>,
    }

    impl FakeProvider {
        fn new(model_reply: &str, fail: bool) -> Arc<Self> {
            Arc::new(Self {
                config: ProviderConfig::new(ProviderKind::OpenAiCompatible, "fake"),
                reply: model_reply.to_string(),
                fail,
                seen: Arc::new(Mutex::new(Vec::new())),
            })
        }
    }

    #[async_trait]
    impl ChatProvider for FakeProvider {
        fn provider_id(&self) -> ProviderId {
            self.config.id
        }
        fn kind(&self) -> ProviderKind {
            self.config.kind
        }
        fn config(&self) -> &ProviderConfig {
            &self.config
        }
        async fn complete(&self, request: ChatRequest) -> Result<ChatOutcome> {
            self.seen.lock().push(request.clone());
            if self.fail {
                return Err(KaalError::Provider("simulated failure".into()));
            }
            Ok(ChatOutcome::text(request.model, self.reply.clone()))
        }
        async fn stream(
            &self,
            request: ChatRequest,
            sink: &mut (dyn FnMut(ChatChunk) + Send),
        ) -> Result<ChatOutcome> {
            let outcome = self.complete(request).await?;
            sink(ChatChunk::Delta(outcome.content.clone()));
            Ok(outcome)
        }
        async fn discover_models(&self) -> Result<Vec<DiscoveredModel>> {
            Ok(Vec::new())
        }
        async fn health(&self) -> Result<ProviderHealth> {
            Ok(ProviderHealth {
                ok: !self.fail,
                latency_ms: 1,
                detail: "fake".into(),
                model_count: Some(0),
            })
        }
    }

    fn participant(provider: Arc<dyn ChatProvider>, model: &str) -> Participant {
        Participant {
            provider,
            model_id: model.into(),
        }
    }

    #[tokio::test]
    async fn parallel_analysis_collects_all_results() {
        let orchestrator = Orchestrator::new(CollaborationConfig::default());
        let participants = vec![
            participant(FakeProvider::new("answer A", false), "model-a"),
            participant(FakeProvider::new("answer B", false), "model-b"),
            participant(FakeProvider::new("", true), "model-c"),
        ];
        let results = orchestrator
            .parallel_analysis(
                &participants,
                &ChatRequest::new("m").message(WireMessage::text(Role::User, "hi")),
            )
            .await;
        assert_eq!(results.len(), 3);
        assert_eq!(results.iter().filter(|(_, r)| r.is_ok()).count(), 2);
    }

    #[tokio::test]
    async fn collaboration_falls_back_to_single_answer() {
        let orchestrator = Orchestrator::new(CollaborationConfig::default());
        let participants = vec![
            participant(FakeProvider::new("only answer", false), "model-a"),
            participant(FakeProvider::new("", true), "model-b"),
        ];
        let judge = participant(FakeProvider::new("judged", false), "judge");
        let (outcome, analyses) = orchestrator
            .collaborate(
                &participants,
                &judge,
                &ChatRequest::new("m").message(WireMessage::text(Role::User, "hi")),
            )
            .await
            .unwrap();
        assert_eq!(outcome.content, "only answer");
        assert_eq!(analyses.len(), 1);
    }

    #[tokio::test]
    async fn judge_synthesis_uses_all_analyses() {
        let judge_provider = FakeProvider::new("synthesised", false);
        let judge = participant(judge_provider.clone(), "judge");
        let orchestrator = Orchestrator::new(CollaborationConfig::default());
        let analyses = vec![
            Analysis {
                model_id: "a".into(),
                content: "first claim".into(),
            },
            Analysis {
                model_id: "b".into(),
                content: "second claim".into(),
            },
        ];
        let outcome = orchestrator
            .synthesise(
                &judge,
                &ChatRequest::new("m").message(WireMessage::text(Role::User, "question")),
                &analyses,
            )
            .await
            .unwrap();
        assert_eq!(outcome.content, "synthesised");
        let seen = judge_provider.seen.lock();
        let prompt = &seen[0].messages[0].content;
        assert!(prompt.contains("first claim"));
        assert!(prompt.contains("second claim"));
    }

    #[tokio::test]
    async fn critique_returns_reviewer_text() {
        let critic = participant(FakeProvider::new("Missing a citation", false), "critic");
        let orchestrator = Orchestrator::new(CollaborationConfig::default());
        let review = orchestrator
            .critique(
                &critic,
                &ChatRequest::new("m").message(WireMessage::text(Role::User, "summarise")),
                "draft",
            )
            .await
            .unwrap();
        assert_eq!(review, "Missing a citation");
    }

    #[test]
    fn collaboration_only_for_expensive_requests() {
        let orchestrator = Orchestrator::new(CollaborationConfig::default());
        let short = TaskProfile::new(TaskKind::Reasoning, 100);
        assert!(!orchestrator.should_collaborate(&short, "short question"));
        let long_prompt = "x".repeat(500);
        assert!(orchestrator.should_collaborate(&short, &long_prompt));
        let chat = TaskProfile::new(TaskKind::Chat, 100);
        assert!(!orchestrator.should_collaborate(&chat, &long_prompt));
    }
}
