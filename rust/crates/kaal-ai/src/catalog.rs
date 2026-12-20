//! Built-in model catalog.
//!
//! Context windows and prices are approximate reference values used for routing
//! and cost estimates until live discovery replaces them. They are not billing
//! data: the provider is always the source of truth.

use kaal_core::{
    LatencyClass, ModelCapabilities, ModelInfo, ModelSource, ProviderId, ProviderKind,
};

#[derive(Debug, Clone, Copy)]
pub struct ModelTemplate {
    pub id: &'static str,
    pub display: &'static str,
    pub context_window: u32,
    pub max_output: u32,
    pub input_cost: f64,
    pub output_cost: f64,
    pub capabilities: ModelCapabilities,
    pub latency: LatencyClass,
    pub coding: u8,
    pub reasoning: u8,
}

const fn caps(vision: bool, tools: bool, reasoning: bool) -> ModelCapabilities {
    ModelCapabilities {
        vision,
        tools,
        streaming: true,
        json_mode: true,
        reasoning,
    }
}

pub const OPENAI: &[ModelTemplate] = &[
    ModelTemplate {
        id: "gpt-4.1",
        display: "GPT-4.1",
        context_window: 1_000_000,
        max_output: 32_768,
        input_cost: 2.0,
        output_cost: 8.0,
        capabilities: caps(true, true, false),
        latency: LatencyClass::Balanced,
        coding: 88,
        reasoning: 84,
    },
    ModelTemplate {
        id: "gpt-4.1-mini",
        display: "GPT-4.1 mini",
        context_window: 1_000_000,
        max_output: 32_768,
        input_cost: 0.4,
        output_cost: 1.6,
        capabilities: caps(true, true, false),
        latency: LatencyClass::Fast,
        coding: 76,
        reasoning: 72,
    },
    ModelTemplate {
        id: "gpt-4o",
        display: "GPT-4o",
        context_window: 128_000,
        max_output: 16_384,
        input_cost: 2.5,
        output_cost: 10.0,
        capabilities: caps(true, true, false),
        latency: LatencyClass::Balanced,
        coding: 82,
        reasoning: 80,
    },
    ModelTemplate {
        id: "gpt-4o-mini",
        display: "GPT-4o mini",
        context_window: 128_000,
        max_output: 16_384,
        input_cost: 0.15,
        output_cost: 0.6,
        capabilities: caps(true, true, false),
        latency: LatencyClass::Fast,
        coding: 68,
        reasoning: 66,
    },
    ModelTemplate {
        id: "o4-mini",
        display: "o4-mini (reasoning)",
        context_window: 200_000,
        max_output: 100_000,
        input_cost: 1.1,
        output_cost: 4.4,
        capabilities: caps(true, true, true),
        latency: LatencyClass::Slow,
        coding: 86,
        reasoning: 92,
    },
];

pub const ANTHROPIC: &[ModelTemplate] = &[
    ModelTemplate {
        id: "claude-sonnet-4-20250514",
        display: "Claude Sonnet 4",
        context_window: 200_000,
        max_output: 64_000,
        input_cost: 3.0,
        output_cost: 15.0,
        capabilities: caps(true, true, true),
        latency: LatencyClass::Balanced,
        coding: 92,
        reasoning: 90,
    },
    ModelTemplate {
        id: "claude-opus-4-20250514",
        display: "Claude Opus 4",
        context_window: 200_000,
        max_output: 64_000,
        input_cost: 15.0,
        output_cost: 75.0,
        capabilities: caps(true, true, true),
        latency: LatencyClass::Slow,
        coding: 95,
        reasoning: 96,
    },
    ModelTemplate {
        id: "claude-3-5-haiku-20241022",
        display: "Claude Haiku 3.5",
        context_window: 200_000,
        max_output: 8_192,
        input_cost: 0.8,
        output_cost: 4.0,
        capabilities: caps(true, true, false),
        latency: LatencyClass::Fast,
        coding: 72,
        reasoning: 70,
    },
];

pub const GOOGLE: &[ModelTemplate] = &[
    ModelTemplate {
        id: "gemini-2.5-pro",
        display: "Gemini 2.5 Pro",
        context_window: 1_048_576,
        max_output: 65_536,
        input_cost: 1.25,
        output_cost: 10.0,
        capabilities: caps(true, true, true),
        latency: LatencyClass::Balanced,
        coding: 87,
        reasoning: 91,
    },
    ModelTemplate {
        id: "gemini-2.5-flash",
        display: "Gemini 2.5 Flash",
        context_window: 1_048_576,
        max_output: 65_536,
        input_cost: 0.3,
        output_cost: 2.5,
        capabilities: caps(true, true, true),
        latency: LatencyClass::Fast,
        coding: 78,
        reasoning: 80,
    },
    ModelTemplate {
        id: "gemini-2.0-flash",
        display: "Gemini 2.0 Flash",
        context_window: 1_048_576,
        max_output: 8_192,
        input_cost: 0.1,
        output_cost: 0.4,
        capabilities: caps(true, true, false),
        latency: LatencyClass::Fast,
        coding: 70,
        reasoning: 70,
    },
];

pub const GROQ: &[ModelTemplate] = &[
    ModelTemplate {
        id: "llama-3.3-70b-versatile",
        display: "Llama 3.3 70B (Groq)",
        context_window: 131_072,
        max_output: 32_768,
        input_cost: 0.59,
        output_cost: 0.79,
        capabilities: caps(false, true, false),
        latency: LatencyClass::Fast,
        coding: 64,
        reasoning: 66,
    },
    ModelTemplate {
        id: "llama-3.1-8b-instant",
        display: "Llama 3.1 8B Instant",
        context_window: 131_072,
        max_output: 8_192,
        input_cost: 0.05,
        output_cost: 0.08,
        capabilities: caps(false, true, false),
        latency: LatencyClass::Fast,
        coding: 45,
        reasoning: 44,
    },
];

pub const NVIDIA: &[ModelTemplate] = &[
    ModelTemplate {
        id: "meta/llama-3.3-70b-instruct",
        display: "Llama 3.3 70B Instruct (NIM)",
        context_window: 131_072,
        max_output: 8_192,
        input_cost: 0.0,
        output_cost: 0.0,
        capabilities: caps(false, true, false),
        latency: LatencyClass::Balanced,
        coding: 62,
        reasoning: 64,
    },
    ModelTemplate {
        id: "nvidia/llama-3.1-nemotron-70b-instruct",
        display: "Nemotron 70B",
        context_window: 131_072,
        max_output: 8_192,
        input_cost: 0.0,
        output_cost: 0.0,
        capabilities: caps(false, true, false),
        latency: LatencyClass::Balanced,
        coding: 60,
        reasoning: 70,
    },
];

pub const OPENROUTER: &[ModelTemplate] = &[
    ModelTemplate {
        id: "anthropic/claude-sonnet-4",
        display: "Claude Sonnet 4 (OpenRouter)",
        context_window: 200_000,
        max_output: 64_000,
        input_cost: 3.0,
        output_cost: 15.0,
        capabilities: caps(true, true, true),
        latency: LatencyClass::Balanced,
        coding: 92,
        reasoning: 90,
    },
    ModelTemplate {
        id: "openai/gpt-4.1",
        display: "GPT-4.1 (OpenRouter)",
        context_window: 1_000_000,
        max_output: 32_768,
        input_cost: 2.0,
        output_cost: 8.0,
        capabilities: caps(true, true, false),
        latency: LatencyClass::Balanced,
        coding: 88,
        reasoning: 84,
    },
    ModelTemplate {
        id: "google/gemini-2.5-pro",
        display: "Gemini 2.5 Pro (OpenRouter)",
        context_window: 1_048_576,
        max_output: 65_536,
        input_cost: 1.25,
        output_cost: 10.0,
        capabilities: caps(true, true, true),
        latency: LatencyClass::Balanced,
        coding: 87,
        reasoning: 91,
    },
    ModelTemplate {
        id: "meta-llama/llama-3.3-70b-instruct",
        display: "Llama 3.3 70B (OpenRouter)",
        context_window: 131_072,
        max_output: 16_384,
        input_cost: 0.12,
        output_cost: 0.3,
        capabilities: caps(false, true, false),
        latency: LatencyClass::Fast,
        coding: 60,
        reasoning: 62,
    },
];

pub const LOCAL: &[ModelTemplate] = &[ModelTemplate {
    id: "local-model",
    display: "Local model",
    context_window: 32_768,
    max_output: 8_192,
    input_cost: 0.0,
    output_cost: 0.0,
    capabilities: caps(false, true, false),
    latency: LatencyClass::Fast,
    coding: 40,
    reasoning: 40,
}];

pub fn templates_for(kind: ProviderKind) -> &'static [ModelTemplate] {
    match kind {
        ProviderKind::OpenAi => OPENAI,
        ProviderKind::Anthropic => ANTHROPIC,
        ProviderKind::Google => GOOGLE,
        ProviderKind::Groq => GROQ,
        ProviderKind::Nvidia => NVIDIA,
        ProviderKind::OpenRouter => OPENROUTER,
        ProviderKind::Local | ProviderKind::OpenAiCompatible => LOCAL,
    }
}

pub fn lookup(model_id: &str) -> Option<&'static ModelTemplate> {
    let normalized = model_id.strip_prefix("models/").unwrap_or(model_id);
    for set in [OPENAI, ANTHROPIC, GOOGLE, GROQ, NVIDIA, OPENROUTER, LOCAL] {
        if let Some(found) = set.iter().find(|m| m.id == normalized) {
            return Some(found);
        }
    }
    // OpenRouter-style ids ("provider/model") match the trailing segment too.
    let tail = normalized.rsplit('/').next().unwrap_or(normalized);
    [OPENAI, ANTHROPIC, GOOGLE, GROQ, NVIDIA, OPENROUTER, LOCAL]
        .iter()
        .flat_map(|set| set.iter())
        .find(|m| m.id == tail || m.id.ends_with(&format!("/{tail}")))
}

pub fn seed_models(provider_id: ProviderId, kind: ProviderKind) -> Vec<ModelInfo> {
    templates_for(kind)
        .iter()
        .map(|template| ModelInfo {
            provider_id,
            model_id: template.id.to_string(),
            display_name: template.display.to_string(),
            context_window: template.context_window,
            max_output_tokens: template.max_output,
            input_cost_per_mtok: template.input_cost,
            output_cost_per_mtok: template.output_cost,
            capabilities: template.capabilities,
            latency_class: template.latency,
            coding_score: template.coding,
            reasoning_score: template.reasoning,
            source: ModelSource::Builtin,
            enabled: true,
            last_seen_at: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_lookups_handle_prefixes() {
        assert_eq!(lookup("gpt-4.1").unwrap().display, "GPT-4.1");
        assert_eq!(
            lookup("models/gemini-2.5-flash").unwrap().id,
            "gemini-2.5-flash"
        );
        assert_eq!(lookup("anthropic/claude-sonnet-4").unwrap().coding, 92);
        assert!(lookup("totally-unknown-model").is_none());
    }

    #[test]
    fn seeding_produces_valid_models() {
        let models = seed_models(ProviderId::new(), ProviderKind::Anthropic);
        assert!(!models.is_empty());
        assert!(models.iter().all(|m| m.context_window > 0 && m.enabled));
        assert!(models.iter().any(|m| m.capabilities.vision));
    }
}
