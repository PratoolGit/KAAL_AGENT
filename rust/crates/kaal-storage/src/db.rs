//! SQLite connection management and migration runner.
//!
//! Migrations are embedded in the binary and applied in order, recorded in
//! `schema_migrations`. KAAL never requires a database server.

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use kaal_core::{KaalError, Result};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{ConnectOptions, SqlitePool};

pub const MIGRATIONS: &[(i64, &str)] = &[(1, include_str!("../migrations/0001_init.sql"))];

#[derive(Debug, Clone)]
pub struct Database {
    pool: SqlitePool,
    path: Option<PathBuf>,
}

impl Database {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let options = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(10))
            .log_statements(tracing::log::LevelFilter::Debug);
        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .acquire_timeout(Duration::from_secs(10))
            .connect_with(options)
            .await
            .map_err(|e| KaalError::Storage(format!("cannot open database: {e}")))?;
        let db = Self {
            pool,
            path: Some(path),
        };
        db.migrate().await?;
        Ok(db)
    }

    /// Single-connection in-memory database, used by tests.
    pub async fn open_in_memory() -> Result<Self> {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")
            .map_err(|e| KaalError::Config(e.to_string()))?
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .map_err(|e| KaalError::Storage(format!("cannot open in-memory database: {e}")))?;
        let db = Self { pool, path: None };
        db.migrate().await?;
        Ok(db)
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub async fn migrate(&self) -> Result<()> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS schema_migrations (\
             version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL)",
        )
        .execute(&self.pool)
        .await?;

        for (version, sql) in MIGRATIONS {
            let applied: Option<(i64,)> =
                sqlx::query_as("SELECT version FROM schema_migrations WHERE version = ?")
                    .bind(version)
                    .fetch_optional(&self.pool)
                    .await?;
            if applied.is_some() {
                continue;
            }
            sqlx::raw_sql(*sql)
                .execute(&self.pool)
                .await
                .map_err(|e| KaalError::Storage(format!("migration {version} failed: {e}")))?;
            sqlx::query("INSERT INTO schema_migrations (version, applied_at) VALUES (?, ?)")
                .bind(version)
                .bind(chrono::Utc::now().to_rfc3339())
                .execute(&self.pool)
                .await?;
            tracing::info!(version, "applied database migration");
        }
        Ok(())
    }

    pub async fn applied_migrations(&self) -> Result<Vec<i64>> {
        let rows: Vec<(i64,)> =
            sqlx::query_as("SELECT version FROM schema_migrations ORDER BY version")
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().map(|(v,)| v).collect())
    }

    /// Consistent point-in-time copy of the database, used before upgrades.
    pub async fn backup_to(&self, destination: impl AsRef<Path>) -> Result<PathBuf> {
        let destination = destination.as_ref().to_path_buf();
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if destination.exists() {
            std::fs::remove_file(&destination)?;
        }
        let target = destination.to_string_lossy().to_string();
        sqlx::query("VACUUM INTO ?")
            .bind(target)
            .execute(&self.pool)
            .await?;
        Ok(destination)
    }

    pub async fn integrity_check(&self) -> Result<()> {
        let rows: Vec<(String,)> = sqlx::query_as("PRAGMA integrity_check")
            .fetch_all(&self.pool)
            .await?;
        let first = rows
            .into_iter()
            .map(|(v,)| v)
            .collect::<Vec<_>>()
            .join("; ");
        if first.eq_ignore_ascii_case("ok") {
            Ok(())
        } else {
            Err(KaalError::Storage(format!(
                "database integrity check failed: {first}"
            )))
        }
    }

    pub async fn close(&self) {
        self.pool.close().await;
    }
}

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

pub fn parse_time(value: &str) -> Result<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|dt| dt.with_timezone(&chrono::Utc))
        .map_err(|e| KaalError::Storage(format!("invalid timestamp `{value}`: {e}")))
}

pub fn parse_opt_time(value: Option<String>) -> Result<Option<chrono::DateTime<chrono::Utc>>> {
    value.map(|v| parse_time(&v)).transpose()
}

pub fn parse_id<T: FromStr>(value: &str) -> Result<T>
where
    T::Err: std::fmt::Display,
{
    value
        .parse()
        .map_err(|e| KaalError::Storage(format!("invalid identifier `{value}`: {e}")))
}

pub fn parse_opt_id<T: FromStr>(value: Option<String>) -> Result<Option<T>>
where
    T::Err: std::fmt::Display,
{
    value.map(|v| parse_id(&v)).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn migrates_in_memory_and_is_idempotent() {
        let db = Database::open_in_memory().await.unwrap();
        assert_eq!(db.applied_migrations().await.unwrap(), vec![1]);
        db.migrate().await.unwrap();
        assert_eq!(db.applied_migrations().await.unwrap(), vec![1]);
        db.integrity_check().await.unwrap();
    }

    #[tokio::test]
    async fn migrates_file_database_and_backs_up() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path().join("kaal.db")).await.unwrap();
        let backup = db.backup_to(dir.path().join("backup.db")).await.unwrap();
        assert!(backup.exists());
        let restored = Database::open(&backup).await.unwrap();
        assert_eq!(restored.applied_migrations().await.unwrap(), vec![1]);
    }

    #[tokio::test]
    async fn fts5_is_available() {
        let db = Database::open_in_memory().await.unwrap();
        sqlx::query(
            "INSERT INTO messages_fts(content, message_id, conversation_id) VALUES (?, ?, ?)",
        )
        .bind("the quick brown fox jumps")
        .bind("m1")
        .bind("c1")
        .execute(db.pool())
        .await
        .unwrap();
        let (count,): (i64,) =
            sqlx::query_as("SELECT count(*) FROM messages_fts WHERE messages_fts MATCH 'quick'")
                .fetch_one(db.pool())
                .await
                .unwrap();
        assert_eq!(count, 1);
    }
}
