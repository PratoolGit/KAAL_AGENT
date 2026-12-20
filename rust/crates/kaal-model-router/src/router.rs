//! Automatic model routing.
//!
//! Selection is deterministic and explainable: capability gates first, then a
//! weighted score over quality, cost, latency and observed reliability. Provider
//! performance is learned from real outcomes, never fabricated.

use std::collections::HashMap;

use kaal_core::{
    KaalError, LatencyClass, ModelCapabilities, ModelInfo, ProviderId, ProviderKind, Result,
    RoutingMode,
};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    Chat,
    Coding,
    Reasoning,
    Vision,
    Summarize,
    Planning,
    Extraction,
    Voice,
}

impl TaskKind {
    /// Cheap keyword heuristic used when the caller has no explicit task type.
    pub fn infer(text: &str, has_images: bool) -> Self {
        if has_images {
            return TaskKind::Vision;
        }
        let lower = text.to_ascii_lowercase();
        let contains = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
        if contains(&[
            "code",
            "rust",
            "typescript",
            "function",
            "compile",
            "bug",
            "refactor",
            "api",
        ]) {
            TaskKind::Coding
        } else if contains(&[
            "plan", "steps", "schedule", "organise", "organize", "workflow",
        ]) {
            TaskKind::Planning
        } else if contains(&[
            "why",
            "prove",
            "analyse",
            "analyze",
            "reason",
            "compare",
            "trade-off",
            "tradeoff",
        ]) {
            TaskKind::Reasoning
        } else if contains(&["summarise", "summarize", "tl;dr", "shorten"]) {
            TaskKind::Summarize
        } else if contains(&["extract", "parse", "json", "table"]) {
            TaskKind::Extraction
        } else {
            TaskKind::Chat
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            TaskKind::Chat => "chat",
            TaskKind::Coding => "coding",
            TaskKind::Reasoning => "reasoning",
            TaskKind::Vision => "vision",
            TaskKind::Summarize => "summarize",
            TaskKind::Planning => "planning",
            TaskKind::Extraction => "extraction",
            TaskKind::Voice => "voice",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskProfile {
    pub kind: TaskKind,
    pub needs_tools: bool,
    pub needs_vision: bool,
    pub needs_reasoning: bool,
    pub prompt_tokens: u32,
    pub expected_output_tokens: u32,
    pub priority_model: Option<String>,
    pub priority_provider: Option<ProviderId>,
}

impl TaskProfile {
    pub fn new(kind: TaskKind, prompt_tokens: u32) -> Self {
        Self {
            kind,
            needs_tools: false,
            needs_vision: false,
            needs_reasoning: matches!(kind, TaskKind::Reasoning | TaskKind::Planning),
            prompt_tokens,
            expected_output_tokens: 1_000,
            priority_model: None,
            priority_provider: None,
        }
    }

    pub fn with_tools(mut self, needs_tools: bool) -> Self {
        self.needs_tools = needs_tools;
        self
    }

    pub fn with_vision(mut self, needs_vision: bool) -> Self {
        self.needs_vision = needs_vision;
        self
    }

    pub fn with_priority(mut self, model: Option<String>, provider: Option<ProviderId>) -> Self {
        self.priority_model = model;
        self.priority_provider = provider;
        self
    }
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub provider_id: ProviderId,
    pub provider_kind: ProviderKind,
    pub model: ModelInfo,
    pub healthy: bool,
}

impl Candidate {
    pub fn label(&self) -> String {
        format!("{}/{}", self.provider_kind.as_str(), self.model.model_id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    pub provider_id: ProviderId,
    pub provider_kind: ProviderKind,
    pub model_id: String,
    pub display_name: String,
    pub score: f32,
    pub reason: String,
    pub estimated_cost_usd: f64,
    pub rejected: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelPerformance {
    pub attempts: u64,
    pub successes: u64,
    pub failures: u64,
    pub total_latency_ms: u64,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub total_cost_usd: f64,
}

impl ModelPerformance {
    pub fn success_rate(&self) -> f32 {
        if self.attempts == 0 {
            0.9
        } else {
            (self.successes as f32 / self.attempts as f32).clamp(0.0, 1.0)
        }
    }

    pub fn average_latency_ms(&self) -> Option<u64> {
        (self.successes > 0).then(|| self.total_latency_ms / self.successes)
    }
}

#[derive(Debug, Default)]
pub struct PerformanceTracker {
    inner: RwLock<HashMap<(ProviderId, String), ModelPerformance>>,
}

impl PerformanceTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_success(
        &self,
        provider_id: ProviderId,
        model_id: &str,
        latency_ms: u64,
        input_tokens: u32,
        output_tokens: u32,
        cost_usd: f64,
    ) {
        let mut map = self.inner.write();
        let entry = map.entry((provider_id, model_id.to_string())).or_default();
        entry.attempts += 1;
        entry.successes += 1;
        entry.total_latency_ms += latency_ms;
        entry.total_input_tokens += input_tokens as u64;
        entry.total_output_tokens += output_tokens as u64;
        entry.total_cost_usd += cost_usd;
    }

    pub fn record_failure(&self, provider_id: ProviderId, model_id: &str) {
        let mut map = self.inner.write();
        let entry = map.entry((provider_id, model_id.to_string())).or_default();
        entry.attempts += 1;
        entry.failures += 1;
    }

    pub fn stats(&self, provider_id: ProviderId, model_id: &str) -> ModelPerformance {
        self.inner
            .read()
            .get(&(provider_id, model_id.to_string()))
            .copied()
            .unwrap_or_default()
    }

    pub fn total_spend_usd(&self) -> f64 {
        self.inner.read().values().map(|p| p.total_cost_usd).sum()
    }
}

#[derive(Debug, Clone)]
pub struct RouterConfig {
    pub mode: RoutingMode,
    pub daily_budget_usd: f64,
    pub spent_today_usd: f64,
    pub max_context_tokens: u32,
}

impl Default for RouterConfig {
    fn default() -> Self {
        Self {
            mode: RoutingMode::Automatic,
            daily_budget_usd: 5.0,
            spent_today_usd: 0.0,
            max_context_tokens: 32_000,
        }
    }
}

pub struct Router {
    pub tracker: PerformanceTracker,
}

impl Router {
    pub fn new() -> Self {
        Self {
            tracker: PerformanceTracker::new(),
        }
    }

    pub fn with_tracker(tracker: PerformanceTracker) -> Self {
        Self { tracker }
    }

    pub fn select(
        &self,
        candidates: &[Candidate],
        profile: &TaskProfile,
        config: &RouterConfig,
    ) -> Result<Selection> {
        if candidates.is_empty() {
            return Err(KaalError::Config(
                "no models are configured; add a provider and a model first".into(),
            ));
        }
        let required_context = profile
            .prompt_tokens
            .saturating_add(profile.expected_output_tokens)
            .min(config.max_context_tokens.max(profile.prompt_tokens));
        let mut rejected = Vec::new();
        let mut scored: Vec<(f32, &Candidate, f64)> = Vec::new();
        let budget_exhausted = config.spent_today_usd >= config.daily_budget_usd;

        for candidate in candidates {
            let model = &candidate.model;
            if !model.enabled {
                rejected.push((candidate.label(), "model disabled".into()));
                continue;
            }
            if !candidate.healthy {
                rejected.push((candidate.label(), "provider unhealthy".into()));
                continue;
            }
            if let Some(reason) = capability_gap(model.capabilities, profile) {
                rejected.push((candidate.label(), reason));
                continue;
            }
            if model.context_window < required_context {
                rejected.push((
                    candidate.label(),
                    format!(
                        "context window {} < required {}",
                        model.context_window, required_context
                    ),
                ));
                continue;
            }
            let cost = model.estimated_cost(profile.prompt_tokens, profile.expected_output_tokens);
            if budget_exhausted && cost > 0.02 {
                rejected.push((candidate.label(), "daily budget exhausted".into()));
                continue;
            }
            let score = self.score(candidate, profile, config, cost);
            scored.push((score, candidate, cost));
        }

        if scored.is_empty() {
            let details = rejected
                .iter()
                .map(|(model, reason)| format!("{model}: {reason}"))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(KaalError::Config(format!(
                "no configured model satisfies this request ({details})"
            )));
        }

        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let (score, best, cost) = scored.remove(0);
        let reason = format!(
            "{} selected for {} (score {:.2}, est. ${:.4})",
            best.model.display_name,
            profile.kind.as_str(),
            score,
            cost
        );
        Ok(Selection {
            provider_id: best.provider_id,
            provider_kind: best.provider_kind,
            model_id: best.model.model_id.clone(),
            display_name: best.model.display_name.clone(),
            score,
            reason,
            estimated_cost_usd: cost,
            rejected,
        })
    }

    fn score(
        &self,
        candidate: &Candidate,
        profile: &TaskProfile,
        config: &RouterConfig,
        cost: f64,
    ) -> f32 {
        let model = &candidate.model;
        let quality = match profile.kind {
            TaskKind::Coding => model.coding_score as f32 / 100.0,
            TaskKind::Reasoning | TaskKind::Planning => model.reasoning_score as f32 / 100.0,
            TaskKind::Extraction => {
                (model.reasoning_score as f32 * 0.6 + model.coding_score as f32 * 0.4) / 100.0
            }
            _ => (model.coding_score as f32 + model.reasoning_score as f32) / 200.0,
        };
        let cost_score = (1.0 / (1.0 + cost * 20.0)) as f32;
        let stats = self.tracker.stats(candidate.provider_id, &model.model_id);
        let reliability = if stats.attempts == 0 {
            if candidate.healthy { 0.9 } else { 0.2 }
        } else {
            stats.success_rate()
        };
        let latency = match stats.average_latency_ms() {
            Some(ms) if ms < 1_500 => 1.0,
            Some(ms) if ms < 4_000 => 0.7,
            Some(ms) if ms < 8_000 => 0.45,
            Some(_) => 0.2,
            None => match model.latency_class {
                LatencyClass::Fast => 1.0,
                LatencyClass::Balanced => 0.65,
                LatencyClass::Slow => 0.3,
            },
        };

        let (w_quality, w_cost, w_latency, w_reliability) = match config.mode {
            RoutingMode::Economy => (0.25, 0.45, 0.20, 0.10),
            RoutingMode::Quality => (0.60, 0.05, 0.10, 0.25),
            RoutingMode::Automatic => (0.45, 0.20, 0.15, 0.20),
            RoutingMode::Manual => (0.45, 0.20, 0.15, 0.20),
        };
        let mut score = quality * w_quality
            + cost_score * w_cost
            + latency * w_latency
            + reliability * w_reliability;

        // Explicit user preferences win ties without overriding capability gates.
        if profile.priority_model.as_deref() == Some(model.model_id.as_str()) {
            score += 0.5;
        }
        if profile.priority_provider == Some(candidate.provider_id) {
            score += 0.1;
        }
        if profile.needs_reasoning && model.capabilities.reasoning {
            score += 0.05;
        }
        score
    }
}

impl Default for Router {
    fn default() -> Self {
        Self::new()
    }
}

fn capability_gap(capabilities: ModelCapabilities, profile: &TaskProfile) -> Option<String> {
    if profile.needs_tools && !capabilities.tools {
        return Some("model cannot call tools".into());
    }
    if profile.needs_vision && !capabilities.vision {
        return Some("model cannot read images".into());
    }
    if profile.needs_reasoning && !capabilities.reasoning && profile.kind == TaskKind::Reasoning {
        // Not fatal, but flagged so a reasoning model wins when available.
        return None;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(id: &str, coding: u8, reasoning: u8, cost: f64, latency: LatencyClass) -> ModelInfo {
        ModelInfo {
            provider_id: ProviderId::new(),
            model_id: id.into(),
            display_name: id.into(),
            context_window: 200_000,
            max_output_tokens: 8_000,
            input_cost_per_mtok: cost,
            output_cost_per_mtok: cost * 3.0,
            capabilities: ModelCapabilities {
                vision: true,
                tools: true,
                streaming: true,
                json_mode: true,
                reasoning: true,
            },
            latency_class: latency,
            coding_score: coding,
            reasoning_score: reasoning,
            source: kaal_core::ModelSource::Builtin,
            enabled: true,
            last_seen_at: None,
        }
    }

    fn candidate(model: ModelInfo) -> Candidate {
        Candidate {
            provider_id: model.provider_id,
            provider_kind: ProviderKind::OpenRouter,
            model,
            healthy: true,
        }
    }

    #[test]
    fn quality_mode_prefers_stronger_model() {
        let router = Router::new();
        let cheap = candidate(model("cheap", 50, 50, 0.1, LatencyClass::Fast));
        let strong = candidate(model("strong", 95, 95, 10.0, LatencyClass::Slow));
        let profile = TaskProfile::new(TaskKind::Coding, 1_000);
        let config = RouterConfig {
            mode: RoutingMode::Quality,
            ..Default::default()
        };
        let selection = router.select(&[cheap, strong], &profile, &config).unwrap();
        assert_eq!(selection.model_id, "strong");
    }

    #[test]
    fn economy_mode_prefers_cheaper_model() {
        let router = Router::new();
        let cheap = candidate(model("cheap", 55, 55, 0.1, LatencyClass::Fast));
        let strong = candidate(model("strong", 95, 95, 20.0, LatencyClass::Slow));
        let profile = TaskProfile::new(TaskKind::Chat, 1_000);
        let config = RouterConfig {
            mode: RoutingMode::Economy,
            ..Default::default()
        };
        let selection = router.select(&[cheap, strong], &profile, &config).unwrap();
        assert_eq!(selection.model_id, "cheap");
    }

    #[test]
    fn capability_gates_exclude_models() {
        let router = Router::new();
        let mut text_only = candidate(model("text", 90, 90, 1.0, LatencyClass::Fast));
        text_only.model.capabilities.vision = false;
        let vision = candidate(model("vision", 80, 80, 1.0, LatencyClass::Fast));
        let profile = TaskProfile::new(TaskKind::Vision, 500).with_vision(true);
        let selection = router
            .select(&[text_only, vision], &profile, &RouterConfig::default())
            .unwrap();
        assert_eq!(selection.model_id, "vision");
        assert!(
            selection
                .rejected
                .iter()
                .any(|(m, r)| m.contains("text") && r.contains("images"))
        );
    }

    #[test]
    fn context_window_is_respected() {
        let router = Router::new();
        let mut small = candidate(model("small", 90, 90, 0.1, LatencyClass::Fast));
        small.model.context_window = 4_000;
        let large = candidate(model("large", 80, 80, 1.0, LatencyClass::Balanced));
        let profile = TaskProfile::new(TaskKind::Chat, 50_000);
        let selection = router
            .select(&[small, large], &profile, &RouterConfig::default())
            .unwrap();
        assert_eq!(selection.model_id, "large");
    }

    #[test]
    fn reliability_feedback_changes_choice() {
        let router = Router::new();
        let fast = candidate(model("fast", 80, 80, 1.0, LatencyClass::Fast));
        let steady = candidate(model("steady", 80, 80, 1.0, LatencyClass::Fast));
        for _ in 0..5 {
            router.tracker.record_failure(fast.provider_id, "fast");
            router
                .tracker
                .record_success(steady.provider_id, "steady", 500, 100, 100, 0.001);
        }
        let selection = router
            .select(
                &[fast, steady],
                &TaskProfile::new(TaskKind::Chat, 1_000),
                &RouterConfig::default(),
            )
            .unwrap();
        assert_eq!(selection.model_id, "steady");
    }

    #[test]
    fn unhealthy_providers_are_skipped() {
        let router = Router::new();
        let mut broken = candidate(model("broken", 99, 99, 0.1, LatencyClass::Fast));
        broken.healthy = false;
        let ok = candidate(model("ok", 60, 60, 1.0, LatencyClass::Fast));
        let selection = router
            .select(
                &[broken, ok],
                &TaskProfile::new(TaskKind::Chat, 100),
                &RouterConfig::default(),
            )
            .unwrap();
        assert_eq!(selection.model_id, "ok");
    }

    #[test]
    fn no_candidates_is_an_actionable_error() {
        let router = Router::new();
        let error = router
            .select(
                &[],
                &TaskProfile::new(TaskKind::Chat, 100),
                &RouterConfig::default(),
            )
            .unwrap_err();
        assert!(error.to_string().contains("add a provider"));
    }

    #[test]
    fn budget_exhaustion_excludes_paid_models() {
        let router = Router::new();
        let paid = candidate(model("paid", 90, 90, 20.0, LatencyClass::Fast));
        let profile = TaskProfile::new(TaskKind::Chat, 20_000);
        let config = RouterConfig {
            daily_budget_usd: 1.0,
            spent_today_usd: 1.0,
            ..Default::default()
        };
        let error = router.select(&[paid], &profile, &config).unwrap_err();
        assert!(error.to_string().contains("budget"));
    }

    #[test]
    fn task_kind_inference() {
        assert_eq!(
            TaskKind::infer("fix this rust compile error", false),
            TaskKind::Coding
        );
        assert_eq!(
            TaskKind::infer("summarize this article", false),
            TaskKind::Summarize
        );
        assert_eq!(
            TaskKind::infer("what is in this image", true),
            TaskKind::Vision
        );
        assert_eq!(TaskKind::infer("hello there", false), TaskKind::Chat);
    }
}
