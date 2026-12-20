//! Registries for tools, MCP servers, integrations, automations, permission
//! rules and the offline sync queue.

use std::collections::BTreeMap;

use kaal_core::{
    AutomationId, AutomationJob, AutomationRun, AutomationTrigger, IntegrationConfig,
    IntegrationId, IntegrationKind, KaalError, McpServerConfig, McpServerId, McpTransport,
    PermissionCategory, PermissionDecision, PermissionRule, Result, RiskLevel, RunId, RunStatus,
    SyncEntity, SyncId, SyncOperation, SyncQueueItem, ToolCategory, ToolSource, ToolSpec,
    WorkflowStep,
};
use serde_json::Value;
use sqlx::Row;

use crate::db::{Database, now, parse_id, parse_opt_time, parse_time};

impl Database {
    // ----------------------------------------------------------------- tools
    pub async fn upsert_tool(&self, tool: &ToolSpec) -> Result<()> {
        sqlx::query(
            "INSERT INTO tool_registry (name, description, input_schema, category, risk, \
             requires_approval, source, enabled, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, 1, ?) \
             ON CONFLICT(name) DO UPDATE SET description = excluded.description, \
             input_schema = excluded.input_schema, category = excluded.category, \
             risk = excluded.risk, requires_approval = excluded.requires_approval, \
             source = excluded.source, updated_at = excluded.updated_at",
        )
        .bind(&tool.name)
        .bind(&tool.description)
        .bind(tool.input_schema.to_string())
        .bind(tool.category.as_str())
        .bind(tool.risk.as_str())
        .bind(tool.requires_approval as i64)
        .bind(match tool.source {
            ToolSource::Builtin => "builtin",
            ToolSource::Mcp => "mcp",
            ToolSource::Integration => "integration",
        })
        .bind(now())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn list_tools(&self) -> Result<Vec<ToolSpec>> {
        let rows = sqlx::query("SELECT * FROM tool_registry ORDER BY name")
            .fetch_all(self.pool())
            .await?;
        rows.iter().map(tool_from_row).collect()
    }

    pub async fn set_tool_enabled(&self, name: &str, enabled: bool) -> Result<()> {
        sqlx::query("UPDATE tool_registry SET enabled = ? WHERE name = ?")
            .bind(enabled as i64)
            .bind(name)
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn is_tool_enabled(&self, name: &str) -> Result<Option<bool>> {
        let row: Option<(i64,)> =
            sqlx::query_as("SELECT enabled FROM tool_registry WHERE name = ?")
                .bind(name)
                .fetch_optional(self.pool())
                .await?;
        Ok(row.map(|(v,)| v != 0))
    }

    pub async fn remove_tools_from_source(&self, source: ToolSource) -> Result<()> {
        let source = match source {
            ToolSource::Builtin => "builtin",
            ToolSource::Mcp => "mcp",
            ToolSource::Integration => "integration",
        };
        sqlx::query("DELETE FROM tool_registry WHERE source = ?")
            .bind(source)
            .execute(self.pool())
            .await?;
        Ok(())
    }

    // ------------------------------------------------------------------- MCP
    pub async fn upsert_mcp_server(&self, server: &McpServerConfig) -> Result<()> {
        sqlx::query(
            "INSERT INTO mcp_servers (id, name, transport, command, args, url, credential_key, env, \
             enabled, trusted, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, transport = excluded.transport, \
             command = excluded.command, args = excluded.args, url = excluded.url, \
             credential_key = excluded.credential_key, env = excluded.env, enabled = excluded.enabled, \
             trusted = excluded.trusted, updated_at = excluded.updated_at",
        )
        .bind(server.id.as_uuid().to_string())
        .bind(&server.name)
        .bind(match server.transport {
            McpTransport::Stdio => "stdio",
            McpTransport::Http => "http",
        })
        .bind(&server.command)
        .bind(serde_json::to_string(&server.args)?)
        .bind(&server.url)
        .bind(&server.credential_key)
        .bind(serde_json::to_string(&server.env)?)
        .bind(server.enabled as i64)
        .bind(server.trusted as i64)
        .bind(server.created_at.to_rfc3339())
        .bind(server.updated_at.to_rfc3339())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn list_mcp_servers(&self) -> Result<Vec<McpServerConfig>> {
        let rows = sqlx::query("SELECT * FROM mcp_servers ORDER BY name")
            .fetch_all(self.pool())
            .await?;
        rows.iter().map(mcp_from_row).collect()
    }

    pub async fn get_mcp_server(&self, id: McpServerId) -> Result<Option<McpServerConfig>> {
        let row = sqlx::query("SELECT * FROM mcp_servers WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .fetch_optional(self.pool())
            .await?;
        row.map(|row| mcp_from_row(&row)).transpose()
    }

    pub async fn delete_mcp_server(&self, id: McpServerId) -> Result<()> {
        sqlx::query("DELETE FROM mcp_servers WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn set_mcp_enabled(&self, id: McpServerId, enabled: bool) -> Result<()> {
        sqlx::query("UPDATE mcp_servers SET enabled = ?, updated_at = ? WHERE id = ?")
            .bind(enabled as i64)
            .bind(now())
            .bind(id.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn set_mcp_trusted(&self, id: McpServerId, trusted: bool) -> Result<()> {
        sqlx::query("UPDATE mcp_servers SET trusted = ?, updated_at = ? WHERE id = ?")
            .bind(trusted as i64)
            .bind(now())
            .bind(id.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    // ---------------------------------------------------------- integrations
    pub async fn upsert_integration(&self, integration: &IntegrationConfig) -> Result<()> {
        sqlx::query(
            "INSERT INTO integrations (id, kind, display_name, settings, credential_key, enabled, \
             connected, last_checked_at, last_error, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET display_name = excluded.display_name, \
             settings = excluded.settings, credential_key = excluded.credential_key, \
             enabled = excluded.enabled, connected = excluded.connected, \
             last_checked_at = excluded.last_checked_at, last_error = excluded.last_error, \
             updated_at = excluded.updated_at",
        )
        .bind(integration.id.as_uuid().to_string())
        .bind(integration.kind.as_str())
        .bind(&integration.display_name)
        .bind(serde_json::to_string(&integration.settings)?)
        .bind(&integration.credential_key)
        .bind(integration.enabled as i64)
        .bind(integration.connected as i64)
        .bind(integration.last_checked_at.map(|t| t.to_rfc3339()))
        .bind(&integration.last_error)
        .bind(integration.created_at.to_rfc3339())
        .bind(integration.updated_at.to_rfc3339())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn list_integrations(&self) -> Result<Vec<IntegrationConfig>> {
        let rows = sqlx::query("SELECT * FROM integrations ORDER BY display_name")
            .fetch_all(self.pool())
            .await?;
        rows.iter().map(integration_from_row).collect()
    }

    pub async fn get_integration(&self, id: IntegrationId) -> Result<Option<IntegrationConfig>> {
        let row = sqlx::query("SELECT * FROM integrations WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .fetch_optional(self.pool())
            .await?;
        row.map(|row| integration_from_row(&row)).transpose()
    }

    pub async fn delete_integration(&self, id: IntegrationId) -> Result<()> {
        sqlx::query("DELETE FROM integrations WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn set_integration_status(
        &self,
        id: IntegrationId,
        connected: bool,
        error: Option<&str>,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE integrations SET connected = ?, last_checked_at = ?, last_error = ?, updated_at = ? \
             WHERE id = ?",
        )
        .bind(connected as i64)
        .bind(now())
        .bind(error)
        .bind(now())
        .bind(id.as_uuid().to_string())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    // ------------------------------------------------------------ automations
    pub async fn upsert_automation(&self, job: &AutomationJob) -> Result<()> {
        sqlx::query(
            "INSERT INTO automation_jobs (id, name, description, trigger, steps, enabled, last_run_at, \
             next_run_at, last_status, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, description = excluded.description, \
             trigger = excluded.trigger, steps = excluded.steps, enabled = excluded.enabled, \
             last_run_at = excluded.last_run_at, next_run_at = excluded.next_run_at, \
             last_status = excluded.last_status, updated_at = excluded.updated_at",
        )
        .bind(job.id.as_uuid().to_string())
        .bind(&job.name)
        .bind(&job.description)
        .bind(serde_json::to_string(&job.trigger)?)
        .bind(serde_json::to_string(&job.steps)?)
        .bind(job.enabled as i64)
        .bind(job.last_run_at.map(|t| t.to_rfc3339()))
        .bind(job.next_run_at.map(|t| t.to_rfc3339()))
        .bind(job.last_status.map(|s| s.as_str().to_string()))
        .bind(job.created_at.to_rfc3339())
        .bind(job.updated_at.to_rfc3339())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn list_automations(&self) -> Result<Vec<AutomationJob>> {
        let rows = sqlx::query("SELECT * FROM automation_jobs ORDER BY created_at DESC")
            .fetch_all(self.pool())
            .await?;
        rows.iter().map(automation_from_row).collect()
    }

    pub async fn get_automation(&self, id: AutomationId) -> Result<Option<AutomationJob>> {
        let row = sqlx::query("SELECT * FROM automation_jobs WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .fetch_optional(self.pool())
            .await?;
        row.map(|row| automation_from_row(&row)).transpose()
    }

    pub async fn delete_automation(&self, id: AutomationId) -> Result<()> {
        sqlx::query("DELETE FROM automation_jobs WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn set_automation_enabled(&self, id: AutomationId, enabled: bool) -> Result<()> {
        sqlx::query("UPDATE automation_jobs SET enabled = ?, updated_at = ? WHERE id = ?")
            .bind(enabled as i64)
            .bind(now())
            .bind(id.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn record_automation_run(&self, job: &AutomationJob) -> Result<()> {
        sqlx::query(
            "UPDATE automation_jobs SET last_run_at = ?, next_run_at = ?, last_status = ?, updated_at = ? \
             WHERE id = ?",
        )
        .bind(job.last_run_at.map(|t| t.to_rfc3339()))
        .bind(job.next_run_at.map(|t| t.to_rfc3339()))
        .bind(job.last_status.map(|s| s.as_str().to_string()))
        .bind(now())
        .bind(job.id.as_uuid().to_string())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn insert_automation_run(&self, run: &AutomationRun) -> Result<()> {
        sqlx::query(
            "INSERT INTO automation_runs (id, job_id, status, started_at, finished_at, output, error) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(run.id.as_uuid().to_string())
        .bind(run.job_id.as_uuid().to_string())
        .bind(run.status.as_str())
        .bind(run.started_at.to_rfc3339())
        .bind(run.finished_at.map(|t| t.to_rfc3339()))
        .bind(&run.output)
        .bind(&run.error)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn update_automation_run(&self, run: &AutomationRun) -> Result<()> {
        sqlx::query(
            "UPDATE automation_runs SET status = ?, finished_at = ?, output = ?, error = ? WHERE id = ?",
        )
        .bind(run.status.as_str())
        .bind(run.finished_at.map(|t| t.to_rfc3339()))
        .bind(&run.output)
        .bind(&run.error)
        .bind(run.id.as_uuid().to_string())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn automation_runs(
        &self,
        job_id: Option<AutomationId>,
        limit: i64,
    ) -> Result<Vec<AutomationRun>> {
        let rows = match job_id {
            Some(job_id) => sqlx::query(
                "SELECT * FROM automation_runs WHERE job_id = ? ORDER BY started_at DESC LIMIT ?",
            )
            .bind(job_id.as_uuid().to_string())
            .bind(limit)
            .fetch_all(self.pool())
            .await?,
            None => {
                sqlx::query("SELECT * FROM automation_runs ORDER BY started_at DESC LIMIT ?")
                    .bind(limit)
                    .fetch_all(self.pool())
                    .await?
            }
        };
        rows.iter().map(run_from_row).collect()
    }

    // ------------------------------------------------------------- permission
    pub async fn replace_permission_rules(&self, rules: &[PermissionRule]) -> Result<()> {
        let mut tx = self.pool().begin().await?;
        sqlx::query("DELETE FROM permission_rules")
            .execute(&mut *tx)
            .await?;
        for rule in rules {
            sqlx::query(
                "INSERT INTO permission_rules (id, category, pattern, decision, note, created_at) \
                 VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(rule.id.as_uuid().to_string())
            .bind(rule.category.as_str())
            .bind(&rule.pattern)
            .bind(rule.decision.as_str())
            .bind(&rule.note)
            .bind(rule.created_at.to_rfc3339())
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn permission_rules(&self) -> Result<Vec<PermissionRule>> {
        let rows = sqlx::query("SELECT * FROM permission_rules ORDER BY category, pattern")
            .fetch_all(self.pool())
            .await?;
        rows.iter().map(rule_from_row).collect()
    }

    // ------------------------------------------------------------------- sync
    pub async fn enqueue_sync(&self, item: &SyncQueueItem) -> Result<()> {
        sqlx::query(
            "INSERT INTO sync_queue (id, entity, entity_id, operation, payload, revision, attempts, \
             last_error, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET payload = excluded.payload, revision = excluded.revision, \
             attempts = excluded.attempts, last_error = excluded.last_error, updated_at = excluded.updated_at",
        )
        .bind(item.id.as_uuid().to_string())
        .bind(item.entity.as_str())
        .bind(&item.entity_id)
        .bind(item.operation.as_str())
        .bind(item.payload.to_string())
        .bind(item.revision)
        .bind(item.attempts as i64)
        .bind(&item.last_error)
        .bind(item.created_at.to_rfc3339())
        .bind(item.updated_at.to_rfc3339())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn pending_sync_items(&self, limit: i64) -> Result<Vec<SyncQueueItem>> {
        let rows = sqlx::query("SELECT * FROM sync_queue ORDER BY created_at ASC LIMIT ?")
            .bind(limit)
            .fetch_all(self.pool())
            .await?;
        rows.iter().map(sync_from_row).collect()
    }

    pub async fn remove_sync_item(&self, id: SyncId) -> Result<()> {
        sqlx::query("DELETE FROM sync_queue WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn fail_sync_item(&self, id: SyncId, error: &str) -> Result<()> {
        sqlx::query(
            "UPDATE sync_queue SET attempts = attempts + 1, last_error = ?, updated_at = ? WHERE id = ?",
        )
        .bind(error)
        .bind(now())
        .bind(id.as_uuid().to_string())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn pending_sync_count(&self) -> Result<i64> {
        let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM sync_queue")
            .fetch_one(self.pool())
            .await?;
        Ok(count)
    }

    pub async fn clear_sync_queue(&self) -> Result<()> {
        sqlx::query("DELETE FROM sync_queue")
            .execute(self.pool())
            .await?;
        Ok(())
    }
}

fn tool_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<ToolSpec> {
    let schema: Value =
        serde_json::from_str(&row.try_get::<String, _>("input_schema")?).unwrap_or(Value::Null);
    let category_raw: String = row.try_get("category")?;
    let category = match category_raw.as_str() {
        "memory" => ToolCategory::Memory,
        "filesystem" => ToolCategory::Filesystem,
        "shell" => ToolCategory::Shell,
        "web" => ToolCategory::Web,
        "computer" => ToolCategory::Computer,
        "browser" => ToolCategory::Browser,
        "mcp" => ToolCategory::Mcp,
        "integration" => ToolCategory::Integration,
        "automation" => ToolCategory::Automation,
        "voice" => ToolCategory::Voice,
        _ => ToolCategory::System,
    };
    let source_raw: String = row.try_get("source")?;
    Ok(ToolSpec {
        name: row.try_get("name")?,
        description: row.try_get("description")?,
        input_schema: schema,
        category,
        risk: RiskLevel::parse(&row.try_get::<String, _>("risk")?),
        requires_approval: row.try_get::<i64, _>("requires_approval")? != 0,
        source: match source_raw.as_str() {
            "mcp" => ToolSource::Mcp,
            "integration" => ToolSource::Integration,
            _ => ToolSource::Builtin,
        },
    })
}

fn mcp_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<McpServerConfig> {
    let transport_raw: String = row.try_get("transport")?;
    let args: Vec<String> =
        serde_json::from_str(&row.try_get::<String, _>("args")?).unwrap_or_default();
    let env: BTreeMap<String, String> =
        serde_json::from_str(&row.try_get::<String, _>("env")?).unwrap_or_default();
    Ok(McpServerConfig {
        id: parse_id(row.try_get::<String, _>("id")?.as_str())?,
        name: row.try_get("name")?,
        transport: if transport_raw == "http" {
            McpTransport::Http
        } else {
            McpTransport::Stdio
        },
        command: row.try_get("command")?,
        args,
        url: row.try_get("url")?,
        credential_key: row.try_get("credential_key")?,
        env,
        enabled: row.try_get::<i64, _>("enabled")? != 0,
        trusted: row.try_get::<i64, _>("trusted")? != 0,
        created_at: parse_time(&row.try_get::<String, _>("created_at")?)?,
        updated_at: parse_time(&row.try_get::<String, _>("updated_at")?)?,
    })
}

fn integration_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<IntegrationConfig> {
    let kind_raw: String = row.try_get("kind")?;
    let kind = IntegrationKind::parse(&kind_raw)
        .ok_or_else(|| KaalError::Storage(format!("unknown integration kind `{kind_raw}`")))?;
    let settings: BTreeMap<String, String> =
        serde_json::from_str(&row.try_get::<String, _>("settings")?).unwrap_or_default();
    Ok(IntegrationConfig {
        id: parse_id(row.try_get::<String, _>("id")?.as_str())?,
        kind,
        display_name: row.try_get("display_name")?,
        settings,
        credential_key: row.try_get("credential_key")?,
        enabled: row.try_get::<i64, _>("enabled")? != 0,
        connected: row.try_get::<i64, _>("connected")? != 0,
        last_checked_at: parse_opt_time(row.try_get("last_checked_at")?)?,
        last_error: row.try_get("last_error")?,
        created_at: parse_time(&row.try_get::<String, _>("created_at")?)?,
        updated_at: parse_time(&row.try_get::<String, _>("updated_at")?)?,
    })
}

fn automation_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<AutomationJob> {
    let trigger: AutomationTrigger = serde_json::from_str(&row.try_get::<String, _>("trigger")?)
        .unwrap_or(AutomationTrigger::Manual);
    let steps: Vec<WorkflowStep> =
        serde_json::from_str(&row.try_get::<String, _>("steps")?).unwrap_or_default();
    let last_status: Option<String> = row.try_get("last_status")?;
    Ok(AutomationJob {
        id: parse_id(row.try_get::<String, _>("id")?.as_str())?,
        name: row.try_get("name")?,
        description: row.try_get("description")?,
        trigger,
        steps,
        enabled: row.try_get::<i64, _>("enabled")? != 0,
        last_run_at: parse_opt_time(row.try_get("last_run_at")?)?,
        next_run_at: parse_opt_time(row.try_get("next_run_at")?)?,
        last_status: last_status.map(|s| RunStatus::parse(&s)),
        created_at: parse_time(&row.try_get::<String, _>("created_at")?)?,
        updated_at: parse_time(&row.try_get::<String, _>("updated_at")?)?,
    })
}

fn run_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<AutomationRun> {
    Ok(AutomationRun {
        id: parse_id::<RunId>(row.try_get::<String, _>("id")?.as_str())?,
        job_id: parse_id(row.try_get::<String, _>("job_id")?.as_str())?,
        status: RunStatus::parse(&row.try_get::<String, _>("status")?),
        started_at: parse_time(&row.try_get::<String, _>("started_at")?)?,
        finished_at: parse_opt_time(row.try_get("finished_at")?)?,
        output: row.try_get("output")?,
        error: row.try_get("error")?,
    })
}

fn rule_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<PermissionRule> {
    let category_raw: String = row.try_get("category")?;
    let category = PermissionCategory::parse(&category_raw).ok_or_else(|| {
        KaalError::Storage(format!("unknown permission category `{category_raw}`"))
    })?;
    Ok(PermissionRule {
        id: parse_id(row.try_get::<String, _>("id")?.as_str())?,
        category,
        pattern: row.try_get("pattern")?,
        decision: PermissionDecision::parse(&row.try_get::<String, _>("decision")?),
        note: row.try_get("note")?,
        created_at: parse_time(&row.try_get::<String, _>("created_at")?)?,
    })
}

fn sync_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<SyncQueueItem> {
    let entity_raw: String = row.try_get("entity")?;
    let entity = match entity_raw.as_str() {
        "conversation" => SyncEntity::Conversation,
        "message" => SyncEntity::Message,
        "memory" => SyncEntity::Memory,
        "automation" => SyncEntity::Automation,
        _ => SyncEntity::Setting,
    };
    let operation_raw: String = row.try_get("operation")?;
    let payload: Value =
        serde_json::from_str(&row.try_get::<String, _>("payload")?).unwrap_or(Value::Null);
    Ok(SyncQueueItem {
        id: parse_id(row.try_get::<String, _>("id")?.as_str())?,
        entity,
        entity_id: row.try_get("entity_id")?,
        operation: if operation_raw == "delete" {
            SyncOperation::Delete
        } else {
            SyncOperation::Upsert
        },
        payload,
        revision: row.try_get("revision")?,
        attempts: row.try_get::<i64, _>("attempts")? as u32,
        last_error: row.try_get("last_error")?,
        created_at: parse_time(&row.try_get::<String, _>("created_at")?)?,
        updated_at: parse_time(&row.try_get::<String, _>("updated_at")?)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn tool(name: &str) -> ToolSpec {
        ToolSpec {
            name: name.into(),
            description: "test tool".into(),
            input_schema: serde_json::json!({"type": "object"}),
            category: ToolCategory::Memory,
            risk: RiskLevel::Low,
            requires_approval: false,
            source: ToolSource::Builtin,
        }
    }

    #[tokio::test]
    async fn tool_registry_upserts_and_toggles() {
        let db = Database::open_in_memory().await.unwrap();
        db.upsert_tool(&tool("memory.save")).await.unwrap();
        db.upsert_tool(&tool("memory.search")).await.unwrap();
        assert_eq!(db.list_tools().await.unwrap().len(), 2);
        db.set_tool_enabled("memory.save", false).await.unwrap();
        assert_eq!(
            db.is_tool_enabled("memory.save").await.unwrap(),
            Some(false)
        );
        db.remove_tools_from_source(ToolSource::Builtin)
            .await
            .unwrap();
        assert!(db.list_tools().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn mcp_servers_round_trip() {
        let db = Database::open_in_memory().await.unwrap();
        let server = McpServerConfig {
            id: McpServerId::new(),
            name: "filesystem".into(),
            transport: McpTransport::Stdio,
            command: Some("npx".into()),
            args: vec![
                "-y".into(),
                "@modelcontextprotocol/server-filesystem".into(),
            ],
            url: None,
            credential_key: None,
            env: BTreeMap::new(),
            enabled: true,
            trusted: true,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        db.upsert_mcp_server(&server).await.unwrap();
        let loaded = db.get_mcp_server(server.id).await.unwrap().unwrap();
        assert_eq!(loaded.args.len(), 2);
        assert!(loaded.trusted);
        db.set_mcp_enabled(server.id, false).await.unwrap();
        assert!(!db.get_mcp_server(server.id).await.unwrap().unwrap().enabled);
    }

    #[tokio::test]
    async fn integrations_track_connection_state() {
        let db = Database::open_in_memory().await.unwrap();
        let integration = IntegrationConfig {
            id: IntegrationId::new(),
            kind: IntegrationKind::GitHub,
            display_name: "GitHub".into(),
            settings: BTreeMap::new(),
            credential_key: Some("integration:github".into()),
            enabled: true,
            connected: false,
            last_checked_at: None,
            last_error: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        db.upsert_integration(&integration).await.unwrap();
        db.set_integration_status(integration.id, true, None)
            .await
            .unwrap();
        let loaded = db.list_integrations().await.unwrap();
        assert_eq!(loaded.len(), 1);
        assert!(loaded[0].connected);
    }

    #[tokio::test]
    async fn automations_and_runs() {
        let db = Database::open_in_memory().await.unwrap();
        let mut job = AutomationJob {
            id: AutomationId::new(),
            name: "Morning brief".into(),
            description: Some("Summarise the day".into()),
            trigger: AutomationTrigger::Schedule {
                cron: "0 8 * * *".into(),
                timezone: None,
            },
            steps: vec![WorkflowStep {
                id: "s1".into(),
                title: "Fetch".into(),
                tool: "memory.search".into(),
                arguments: serde_json::json!({"query": "today"}),
                condition: None,
                retries: 1,
                continue_on_error: false,
            }],
            enabled: true,
            last_run_at: None,
            next_run_at: Some(Utc::now()),
            last_status: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        db.upsert_automation(&job).await.unwrap();
        let loaded = db.list_automations().await.unwrap();
        assert_eq!(loaded[0].steps.len(), 1);

        let run = AutomationRun {
            id: RunId::new(),
            job_id: job.id,
            status: RunStatus::Running,
            started_at: Utc::now(),
            finished_at: None,
            output: None,
            error: None,
        };
        db.insert_automation_run(&run).await.unwrap();
        let mut finished = run.clone();
        finished.status = RunStatus::Succeeded;
        finished.finished_at = Some(Utc::now());
        db.update_automation_run(&finished).await.unwrap();
        assert_eq!(
            db.automation_runs(Some(job.id), 10).await.unwrap()[0].status,
            RunStatus::Succeeded
        );

        job.enabled = false;
        db.upsert_automation(&job).await.unwrap();
        assert!(!db.get_automation(job.id).await.unwrap().unwrap().enabled);
    }

    #[tokio::test]
    async fn permission_rules_replace_atomically() {
        let db = Database::open_in_memory().await.unwrap();
        db.replace_permission_rules(&[PermissionRule::new(
            PermissionCategory::Shell,
            "git *",
            PermissionDecision::Allow,
        )])
        .await
        .unwrap();
        assert_eq!(db.permission_rules().await.unwrap().len(), 1);
        db.replace_permission_rules(&[]).await.unwrap();
        assert!(db.permission_rules().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn sync_queue_tracks_failures() {
        let db = Database::open_in_memory().await.unwrap();
        let item = SyncQueueItem {
            id: SyncId::new(),
            entity: SyncEntity::Conversation,
            entity_id: "conv-1".into(),
            operation: SyncOperation::Upsert,
            payload: serde_json::json!({"title": "hello"}),
            revision: 1,
            attempts: 0,
            last_error: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        db.enqueue_sync(&item).await.unwrap();
        assert_eq!(db.pending_sync_count().await.unwrap(), 1);
        db.fail_sync_item(item.id, "offline").await.unwrap();
        let pending = db.pending_sync_items(10).await.unwrap();
        assert_eq!(pending[0].attempts, 1);
        db.remove_sync_item(item.id).await.unwrap();
        assert_eq!(db.pending_sync_count().await.unwrap(), 0);
    }
}
