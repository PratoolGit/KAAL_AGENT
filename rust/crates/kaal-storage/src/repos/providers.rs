//! Settings, provider and model repositories.

use std::collections::BTreeMap;

use kaal_core::{
    AppSettings, KaalError, LatencyClass, ModelCapabilities, ModelInfo, ModelSource,
    ProviderConfig, ProviderId, ProviderKind, Result,
};
use sqlx::Row;

use crate::db::{Database, now, parse_id, parse_opt_time, parse_time};

const SETTINGS_KEY: &str = "app";

impl Database {
    pub async fn load_settings(&self) -> Result<AppSettings> {
        match self.get_setting(SETTINGS_KEY).await? {
            Some(value) => Ok(serde_json::from_value(value).unwrap_or_default()),
            None => Ok(AppSettings::default()),
        }
    }

    pub async fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        self.set_setting(SETTINGS_KEY, serde_json::to_value(settings)?)
            .await
    }

    pub async fn get_setting(&self, key: &str) -> Result<Option<serde_json::Value>> {
        let row: Option<(String,)> = sqlx::query_as("SELECT value FROM app_settings WHERE key = ?")
            .bind(key)
            .fetch_optional(self.pool())
            .await?;
        Ok(row.and_then(|(v,)| serde_json::from_str(&v).ok()))
    }

    pub async fn set_setting(&self, key: &str, value: serde_json::Value) -> Result<()> {
        sqlx::query(
            "INSERT INTO app_settings (key, value, updated_at) VALUES (?, ?, ?) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        )
        .bind(key)
        .bind(value.to_string())
        .bind(now())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn upsert_provider(&self, provider: &ProviderConfig) -> Result<()> {
        sqlx::query(
            "INSERT INTO providers (id, kind, name, base_url, credential_key, enabled, headers, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET kind = excluded.kind, name = excluded.name, \
             base_url = excluded.base_url, credential_key = excluded.credential_key, \
             enabled = excluded.enabled, headers = excluded.headers, updated_at = excluded.updated_at",
        )
        .bind(provider.id.as_uuid().to_string())
        .bind(provider.kind.as_str())
        .bind(&provider.name)
        .bind(&provider.base_url)
        .bind(&provider.credential_key)
        .bind(provider.enabled as i64)
        .bind(serde_json::to_string(&provider.headers)?)
        .bind(provider.created_at.to_rfc3339())
        .bind(provider.updated_at.to_rfc3339())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn list_providers(&self) -> Result<Vec<ProviderConfig>> {
        let rows = sqlx::query("SELECT * FROM providers ORDER BY name")
            .fetch_all(self.pool())
            .await?;
        rows.iter().map(provider_from_row).collect()
    }

    pub async fn get_provider(&self, id: ProviderId) -> Result<Option<ProviderConfig>> {
        let row = sqlx::query("SELECT * FROM providers WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .fetch_optional(self.pool())
            .await?;
        row.map(|row| provider_from_row(&row)).transpose()
    }

    pub async fn set_provider_enabled(&self, id: ProviderId, enabled: bool) -> Result<()> {
        sqlx::query("UPDATE providers SET enabled = ?, updated_at = ? WHERE id = ?")
            .bind(enabled as i64)
            .bind(now())
            .bind(id.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn delete_provider(&self, id: ProviderId) -> Result<()> {
        sqlx::query("DELETE FROM providers WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn upsert_model(&self, model: &ModelInfo) -> Result<()> {
        sqlx::query(
            "INSERT INTO models (provider_id, model_id, display_name, context_window, max_output_tokens, \
             input_cost, output_cost, capabilities, latency_class, coding_score, reasoning_score, source, \
             enabled, last_seen_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT(provider_id, model_id) DO UPDATE SET display_name = excluded.display_name, \
             context_window = excluded.context_window, max_output_tokens = excluded.max_output_tokens, \
             input_cost = excluded.input_cost, output_cost = excluded.output_cost, \
             capabilities = excluded.capabilities, latency_class = excluded.latency_class, \
             coding_score = excluded.coding_score, reasoning_score = excluded.reasoning_score, \
             source = excluded.source, last_seen_at = excluded.last_seen_at",
        )
        .bind(model.provider_id.as_uuid().to_string())
        .bind(&model.model_id)
        .bind(&model.display_name)
        .bind(model.context_window as i64)
        .bind(model.max_output_tokens as i64)
        .bind(model.input_cost_per_mtok)
        .bind(model.output_cost_per_mtok)
        .bind(serde_json::to_string(&model.capabilities)?)
        .bind(match model.latency_class {
            LatencyClass::Fast => "fast",
            LatencyClass::Balanced => "balanced",
            LatencyClass::Slow => "slow",
        })
        .bind(model.coding_score as i64)
        .bind(model.reasoning_score as i64)
        .bind(match model.source {
            ModelSource::Builtin => "builtin",
            ModelSource::Discovered => "discovered",
            ModelSource::Manual => "manual",
        })
        .bind(model.enabled as i64)
        .bind(model.last_seen_at.map(|t| t.to_rfc3339()))
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        let rows = sqlx::query("SELECT * FROM models ORDER BY display_name")
            .fetch_all(self.pool())
            .await?;
        rows.iter().map(model_from_row).collect()
    }

    pub async fn models_for_provider(&self, provider_id: ProviderId) -> Result<Vec<ModelInfo>> {
        let rows = sqlx::query("SELECT * FROM models WHERE provider_id = ? ORDER BY display_name")
            .bind(provider_id.as_uuid().to_string())
            .fetch_all(self.pool())
            .await?;
        rows.iter().map(model_from_row).collect()
    }

    pub async fn get_model(
        &self,
        provider_id: ProviderId,
        model_id: &str,
    ) -> Result<Option<ModelInfo>> {
        let row = sqlx::query("SELECT * FROM models WHERE provider_id = ? AND model_id = ?")
            .bind(provider_id.as_uuid().to_string())
            .bind(model_id)
            .fetch_optional(self.pool())
            .await?;
        row.map(|row| model_from_row(&row)).transpose()
    }

    pub async fn find_model_by_slug(&self, model_id: &str) -> Result<Option<ModelInfo>> {
        let row = sqlx::query("SELECT * FROM models WHERE model_id = ? AND enabled = 1 LIMIT 1")
            .bind(model_id)
            .fetch_optional(self.pool())
            .await?;
        row.map(|row| model_from_row(&row)).transpose()
    }

    pub async fn set_model_enabled(
        &self,
        provider_id: ProviderId,
        model_id: &str,
        enabled: bool,
    ) -> Result<()> {
        sqlx::query("UPDATE models SET enabled = ? WHERE provider_id = ? AND model_id = ?")
            .bind(enabled as i64)
            .bind(provider_id.as_uuid().to_string())
            .bind(model_id)
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn delete_models_for_provider(&self, provider_id: ProviderId) -> Result<()> {
        sqlx::query("DELETE FROM models WHERE provider_id = ?")
            .bind(provider_id.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn count_models(&self) -> Result<i64> {
        let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM models")
            .fetch_one(self.pool())
            .await?;
        Ok(count)
    }
}

fn provider_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<ProviderConfig> {
    let kind_raw: String = row.try_get("kind")?;
    let kind = ProviderKind::parse(&kind_raw)
        .ok_or_else(|| KaalError::Storage(format!("unknown provider kind `{kind_raw}`")))?;
    let headers: BTreeMap<String, String> =
        serde_json::from_str(&row.try_get::<String, _>("headers")?).unwrap_or_default();
    Ok(ProviderConfig {
        id: parse_id(row.try_get::<String, _>("id")?.as_str())?,
        kind,
        name: row.try_get("name")?,
        base_url: row.try_get("base_url")?,
        credential_key: row.try_get("credential_key")?,
        enabled: row.try_get::<i64, _>("enabled")? != 0,
        headers,
        created_at: parse_time(&row.try_get::<String, _>("created_at")?)?,
        updated_at: parse_time(&row.try_get::<String, _>("updated_at")?)?,
    })
}

fn model_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<ModelInfo> {
    let capabilities: ModelCapabilities =
        serde_json::from_str(&row.try_get::<String, _>("capabilities")?).unwrap_or_default();
    let latency: String = row.try_get("latency_class")?;
    let source: String = row.try_get("source")?;
    Ok(ModelInfo {
        provider_id: parse_id(row.try_get::<String, _>("provider_id")?.as_str())?,
        model_id: row.try_get("model_id")?,
        display_name: row.try_get("display_name")?,
        context_window: row.try_get::<i64, _>("context_window")? as u32,
        max_output_tokens: row.try_get::<i64, _>("max_output_tokens")? as u32,
        input_cost_per_mtok: row.try_get("input_cost")?,
        output_cost_per_mtok: row.try_get("output_cost")?,
        capabilities,
        latency_class: match latency.as_str() {
            "fast" => LatencyClass::Fast,
            "slow" => LatencyClass::Slow,
            _ => LatencyClass::Balanced,
        },
        coding_score: row.try_get::<i64, _>("coding_score")? as u8,
        reasoning_score: row.try_get::<i64, _>("reasoning_score")? as u8,
        source: match source.as_str() {
            "discovered" => ModelSource::Discovered,
            "manual" => ModelSource::Manual,
            _ => ModelSource::Builtin,
        },
        enabled: row.try_get::<i64, _>("enabled")? != 0,
        last_seen_at: parse_opt_time(row.try_get("last_seen_at")?)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_model(provider_id: ProviderId, id: &str) -> ModelInfo {
        ModelInfo {
            provider_id,
            model_id: id.into(),
            display_name: id.into(),
            context_window: 128_000,
            max_output_tokens: 8_192,
            input_cost_per_mtok: 1.0,
            output_cost_per_mtok: 2.0,
            capabilities: ModelCapabilities {
                vision: true,
                tools: true,
                streaming: true,
                json_mode: true,
                reasoning: true,
            },
            latency_class: LatencyClass::Fast,
            coding_score: 80,
            reasoning_score: 85,
            source: ModelSource::Builtin,
            enabled: true,
            last_seen_at: None,
        }
    }

    #[tokio::test]
    async fn settings_round_trip() {
        let db = Database::open_in_memory().await.unwrap();
        let mut settings = db.load_settings().await.unwrap();
        assert!(!settings.onboarding_complete);
        settings.onboarding_complete = true;
        settings.default_model = Some("test/model".into());
        db.save_settings(&settings).await.unwrap();
        let loaded = db.load_settings().await.unwrap();
        assert!(loaded.onboarding_complete);
        assert_eq!(loaded.default_model.as_deref(), Some("test/model"));
    }

    #[tokio::test]
    async fn providers_and_models_round_trip() {
        let db = Database::open_in_memory().await.unwrap();
        let mut provider = ProviderConfig::new(ProviderKind::OpenRouter, "OpenRouter");
        provider.enabled = true;
        db.upsert_provider(&provider).await.unwrap();

        let model = sample_model(provider.id, "anthropic/claude-sonnet-4");
        db.upsert_model(&model).await.unwrap();
        db.upsert_model(&sample_model(provider.id, "openai/gpt-4.1"))
            .await
            .unwrap();

        assert_eq!(db.list_providers().await.unwrap().len(), 1);
        assert_eq!(db.models_for_provider(provider.id).await.unwrap().len(), 2);
        assert!(
            db.find_model_by_slug("openai/gpt-4.1")
                .await
                .unwrap()
                .is_some()
        );

        let loaded = db
            .get_model(provider.id, "anthropic/claude-sonnet-4")
            .await
            .unwrap()
            .unwrap();
        assert!(loaded.capabilities.vision);
        assert_eq!(loaded.context_window, 128_000);

        db.delete_provider(provider.id).await.unwrap();
        assert_eq!(db.count_models().await.unwrap(), 0);
    }

    #[tokio::test]
    async fn provider_updates_do_not_duplicate() {
        let db = Database::open_in_memory().await.unwrap();
        let mut provider = ProviderConfig::new(ProviderKind::Groq, "Groq");
        db.upsert_provider(&provider).await.unwrap();
        provider.name = "Groq (fast)".into();
        provider.base_url = "https://api.groq.com/openai/v1".into();
        db.upsert_provider(&provider).await.unwrap();
        let providers = db.list_providers().await.unwrap();
        assert_eq!(providers.len(), 1);
        assert_eq!(providers[0].name, "Groq (fast)");
    }
}
