//! Task, step, approval and execution-log repositories.

use kaal_core::{
    AgentMode, ApprovalRequest, ApprovalStatus, ConversationId, ExecutionLogEntry, KaalError,
    PermissionCategory, Result, RiskLevel, StepId, StepStatus, Task, TaskId, TaskStatus, TaskStep,
};
use serde_json::Value;
use sqlx::Row;

use crate::db::{Database, now, parse_id, parse_opt_id, parse_opt_time, parse_time};

impl Database {
    pub async fn insert_task(&self, task: &Task) -> Result<()> {
        sqlx::query(
            "INSERT INTO tasks (id, conversation_id, objective, mode, status, summary, result, error, \
             total_steps, completed_steps, created_at, updated_at, completed_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(task.id.as_uuid().to_string())
        .bind(task.conversation_id.map(|c| c.as_uuid().to_string()))
        .bind(&task.objective)
        .bind(task.mode.as_str())
        .bind(task.status.as_str())
        .bind(&task.summary)
        .bind(&task.result)
        .bind(&task.error)
        .bind(task.total_steps as i64)
        .bind(task.completed_steps as i64)
        .bind(task.created_at.to_rfc3339())
        .bind(task.updated_at.to_rfc3339())
        .bind(task.completed_at.map(|t| t.to_rfc3339()))
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn update_task(&self, task: &Task) -> Result<()> {
        let result = sqlx::query(
            "UPDATE tasks SET status = ?, summary = ?, result = ?, error = ?, total_steps = ?, \
             completed_steps = ?, updated_at = ?, completed_at = ? WHERE id = ?",
        )
        .bind(task.status.as_str())
        .bind(&task.summary)
        .bind(&task.result)
        .bind(&task.error)
        .bind(task.total_steps as i64)
        .bind(task.completed_steps as i64)
        .bind(now())
        .bind(task.completed_at.map(|t| t.to_rfc3339()))
        .bind(task.id.as_uuid().to_string())
        .execute(self.pool())
        .await?;
        if result.rows_affected() == 0 {
            return Err(KaalError::NotFound("task".into()));
        }
        Ok(())
    }

    pub async fn get_task(&self, id: TaskId) -> Result<Option<Task>> {
        let row = sqlx::query("SELECT * FROM tasks WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .fetch_optional(self.pool())
            .await?;
        row.map(|row| task_from_row(&row)).transpose()
    }

    pub async fn list_tasks(&self, status: Option<TaskStatus>, limit: i64) -> Result<Vec<Task>> {
        let rows = match status {
            Some(status) => {
                sqlx::query("SELECT * FROM tasks WHERE status = ? ORDER BY created_at DESC LIMIT ?")
                    .bind(status.as_str())
                    .bind(limit)
                    .fetch_all(self.pool())
                    .await?
            }
            None => {
                sqlx::query("SELECT * FROM tasks ORDER BY created_at DESC LIMIT ?")
                    .bind(limit)
                    .fetch_all(self.pool())
                    .await?
            }
        };
        rows.iter().map(task_from_row).collect()
    }

    /// Tasks that were interrupted mid-run, used for recovery after restart.
    pub async fn unfinished_tasks(&self) -> Result<Vec<Task>> {
        let rows = sqlx::query(
            "SELECT * FROM tasks WHERE status IN ('pending','planning','running','verifying','awaiting_approval') \
             ORDER BY created_at ASC",
        )
        .fetch_all(self.pool())
        .await?;
        rows.iter().map(task_from_row).collect()
    }

    pub async fn delete_task(&self, id: TaskId) -> Result<()> {
        sqlx::query("DELETE FROM tasks WHERE id = ?")
            .bind(id.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn insert_step(&self, step: &TaskStep) -> Result<()> {
        sqlx::query(
            "INSERT INTO task_steps (id, task_id, idx, title, tool, arguments, status, result, error, \
             attempts, verification, started_at, finished_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(step.id.as_uuid().to_string())
        .bind(step.task_id.as_uuid().to_string())
        .bind(step.index as i64)
        .bind(&step.title)
        .bind(&step.tool)
        .bind(step.arguments.to_string())
        .bind(step.status.as_str())
        .bind(&step.result)
        .bind(&step.error)
        .bind(step.attempts as i64)
        .bind(&step.verification)
        .bind(step.started_at.map(|t| t.to_rfc3339()))
        .bind(step.finished_at.map(|t| t.to_rfc3339()))
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn update_step(&self, step: &TaskStep) -> Result<()> {
        sqlx::query(
            "UPDATE task_steps SET status = ?, result = ?, error = ?, attempts = ?, verification = ?, \
             started_at = ?, finished_at = ? WHERE id = ?",
        )
        .bind(step.status.as_str())
        .bind(&step.result)
        .bind(&step.error)
        .bind(step.attempts as i64)
        .bind(&step.verification)
        .bind(step.started_at.map(|t| t.to_rfc3339()))
        .bind(step.finished_at.map(|t| t.to_rfc3339()))
        .bind(step.id.as_uuid().to_string())
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn list_steps(&self, task_id: TaskId) -> Result<Vec<TaskStep>> {
        let rows = sqlx::query("SELECT * FROM task_steps WHERE task_id = ? ORDER BY idx ASC")
            .bind(task_id.as_uuid().to_string())
            .fetch_all(self.pool())
            .await?;
        rows.iter().map(step_from_row).collect()
    }

    pub async fn insert_approval(&self, approval: &ApprovalRequest) -> Result<()> {
        sqlx::query(
            "INSERT INTO approvals (id, task_id, step_id, tool, arguments, category, risk, summary, \
             action_hash, status, created_at, decided_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(approval.id.as_uuid().to_string())
        .bind(approval.task_id.map(|t| t.as_uuid().to_string()))
        .bind(approval.step_id.map(|s| s.as_uuid().to_string()))
        .bind(&approval.tool)
        .bind(approval.arguments.to_string())
        .bind(approval.category.as_str())
        .bind(approval.risk.as_str())
        .bind(&approval.summary)
        .bind(&approval.action_hash)
        .bind(approval.status.as_str())
        .bind(approval.created_at.to_rfc3339())
        .bind(approval.decided_at.map(|t| t.to_rfc3339()))
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn decide_approval(
        &self,
        id: kaal_core::ApprovalId,
        status: ApprovalStatus,
    ) -> Result<()> {
        sqlx::query("UPDATE approvals SET status = ?, decided_at = ? WHERE id = ?")
            .bind(status.as_str())
            .bind(now())
            .bind(id.as_uuid().to_string())
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn pending_approvals(&self) -> Result<Vec<ApprovalRequest>> {
        let rows =
            sqlx::query("SELECT * FROM approvals WHERE status = 'pending' ORDER BY created_at ASC")
                .fetch_all(self.pool())
                .await?;
        rows.iter().map(approval_from_row).collect()
    }

    pub async fn log_execution(
        &self,
        kind: &str,
        actor: &str,
        summary: &str,
        detail: Option<&str>,
        task_id: Option<TaskId>,
        success: bool,
    ) -> Result<i64> {
        let result = sqlx::query(
            "INSERT INTO execution_logs (kind, actor, summary, detail, task_id, success, created_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(kind)
        .bind(actor)
        .bind(summary)
        .bind(detail.map(kaal_core::text::redact_secrets))
        .bind(task_id.map(|t| t.as_uuid().to_string()))
        .bind(success as i64)
        .bind(now())
        .execute(self.pool())
        .await?;
        Ok(result.last_insert_rowid())
    }

    pub async fn execution_logs(&self, limit: i64) -> Result<Vec<ExecutionLogEntry>> {
        let rows = sqlx::query("SELECT * FROM execution_logs ORDER BY created_at DESC LIMIT ?")
            .bind(limit)
            .fetch_all(self.pool())
            .await?;
        rows.iter().map(log_from_row).collect()
    }

    pub async fn task_counts(&self) -> Result<Vec<(TaskStatus, i64)>> {
        let rows: Vec<(String, i64)> =
            sqlx::query_as("SELECT status, count(*) FROM tasks GROUP BY status")
                .fetch_all(self.pool())
                .await?;
        Ok(rows
            .into_iter()
            .map(|(status, count)| (TaskStatus::parse(&status), count))
            .collect())
    }
}

fn task_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<Task> {
    Ok(Task {
        id: parse_id(row.try_get::<String, _>("id")?.as_str())?,
        conversation_id: parse_opt_id::<ConversationId>(row.try_get("conversation_id")?)?,
        objective: row.try_get("objective")?,
        mode: AgentMode::parse(&row.try_get::<String, _>("mode")?),
        status: TaskStatus::parse(&row.try_get::<String, _>("status")?),
        summary: row.try_get("summary")?,
        result: row.try_get("result")?,
        error: row.try_get("error")?,
        total_steps: row.try_get::<i64, _>("total_steps")? as u32,
        completed_steps: row.try_get::<i64, _>("completed_steps")? as u32,
        created_at: parse_time(&row.try_get::<String, _>("created_at")?)?,
        updated_at: parse_time(&row.try_get::<String, _>("updated_at")?)?,
        completed_at: parse_opt_time(row.try_get("completed_at")?)?,
    })
}

fn step_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<TaskStep> {
    let arguments: Value =
        serde_json::from_str(&row.try_get::<String, _>("arguments")?).unwrap_or(Value::Null);
    Ok(TaskStep {
        id: parse_id(row.try_get::<String, _>("id")?.as_str())?,
        task_id: parse_id(row.try_get::<String, _>("task_id")?.as_str())?,
        index: row.try_get::<i64, _>("idx")? as u32,
        title: row.try_get("title")?,
        tool: row.try_get("tool")?,
        arguments,
        status: StepStatus::parse(&row.try_get::<String, _>("status")?),
        result: row.try_get("result")?,
        error: row.try_get("error")?,
        attempts: row.try_get::<i64, _>("attempts")? as u32,
        verification: row.try_get("verification")?,
        started_at: parse_opt_time(row.try_get("started_at")?)?,
        finished_at: parse_opt_time(row.try_get("finished_at")?)?,
    })
}

fn approval_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<ApprovalRequest> {
    let category_raw: String = row.try_get("category")?;
    let category = PermissionCategory::parse(&category_raw).ok_or_else(|| {
        KaalError::Storage(format!("unknown permission category `{category_raw}`"))
    })?;
    let status_raw: String = row.try_get("status")?;
    let status = match status_raw.as_str() {
        "approved" => ApprovalStatus::Approved,
        "denied" => ApprovalStatus::Denied,
        "expired" => ApprovalStatus::Expired,
        _ => ApprovalStatus::Pending,
    };
    let arguments: Value =
        serde_json::from_str(&row.try_get::<String, _>("arguments")?).unwrap_or(Value::Null);
    Ok(ApprovalRequest {
        id: parse_id(row.try_get::<String, _>("id")?.as_str())?,
        task_id: parse_opt_id::<TaskId>(row.try_get("task_id")?)?,
        step_id: parse_opt_id::<StepId>(row.try_get("step_id")?)?,
        tool: row.try_get("tool")?,
        arguments,
        category,
        risk: RiskLevel::parse(&row.try_get::<String, _>("risk")?),
        summary: row.try_get("summary")?,
        action_hash: row.try_get("action_hash")?,
        status,
        created_at: parse_time(&row.try_get::<String, _>("created_at")?)?,
        decided_at: parse_opt_time(row.try_get("decided_at")?)?,
    })
}

fn log_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<ExecutionLogEntry> {
    Ok(ExecutionLogEntry {
        id: row.try_get::<i64, _>("id")?,
        kind: row.try_get("kind")?,
        actor: row.try_get("actor")?,
        summary: row.try_get("summary")?,
        detail: row.try_get("detail")?,
        task_id: parse_opt_id::<TaskId>(row.try_get("task_id")?)?,
        success: row.try_get::<i64, _>("success")? != 0,
        created_at: parse_time(&row.try_get::<String, _>("created_at")?)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kaal_core::ApprovalId;

    #[tokio::test]
    async fn tasks_steps_and_recovery() {
        let db = Database::open_in_memory().await.unwrap();
        let mut task = Task::new("Summarise the inbox", AgentMode::Execute);
        task.status = TaskStatus::Running;
        db.insert_task(&task).await.unwrap();

        let mut step = TaskStep::new(task.id, 0, "Fetch mail", "gmail.list");
        step.status = StepStatus::Running;
        db.insert_step(&step).await.unwrap();

        let unfinished = db.unfinished_tasks().await.unwrap();
        assert_eq!(unfinished.len(), 1);
        assert_eq!(unfinished[0].id, task.id);

        step.status = StepStatus::Succeeded;
        step.result = Some("3 messages".into());
        step.verification = Some("verified: 3 messages returned".into());
        db.update_step(&step).await.unwrap();

        task.status = TaskStatus::Completed;
        task.completed_steps = 1;
        task.total_steps = 1;
        task.completed_at = Some(chrono::Utc::now());
        db.update_task(&task).await.unwrap();

        let steps = db.list_steps(task.id).await.unwrap();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].status, StepStatus::Succeeded);
        assert!(db.unfinished_tasks().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn approvals_are_tracked() {
        let db = Database::open_in_memory().await.unwrap();
        let approval = ApprovalRequest {
            id: ApprovalId::new(),
            task_id: None,
            step_id: None,
            tool: "shell.exec".into(),
            arguments: serde_json::json!({"command": "dir"}),
            category: PermissionCategory::Shell,
            risk: RiskLevel::High,
            summary: "Run dir".into(),
            action_hash: "abc".into(),
            status: ApprovalStatus::Pending,
            created_at: chrono::Utc::now(),
            decided_at: None,
        };
        db.insert_approval(&approval).await.unwrap();
        assert_eq!(db.pending_approvals().await.unwrap().len(), 1);
        db.decide_approval(approval.id, ApprovalStatus::Approved)
            .await
            .unwrap();
        assert!(db.pending_approvals().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn execution_logs_are_redacted() {
        let db = Database::open_in_memory().await.unwrap();
        db.log_execution(
            "tool",
            "agent",
            "called provider",
            Some("Authorization: Bearer abcdefghijklmnop1234"),
            None,
            false,
        )
        .await
        .unwrap();
        let logs = db.execution_logs(10).await.unwrap();
        assert_eq!(logs.len(), 1);
        assert!(
            !logs[0]
                .detail
                .as_deref()
                .unwrap()
                .contains("abcdefghijklmnop1234")
        );
        assert!(!logs[0].success);
    }
}
