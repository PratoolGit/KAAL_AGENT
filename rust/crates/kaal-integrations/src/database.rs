//! Database connectors: PostgreSQL (read-only SQL) and MongoDB.

use std::time::Duration;

use async_trait::async_trait;
use kaal_core::{KaalError, Result};
use kaal_security::SecretString;
use serde_json::{Value, json};

use crate::{ActionSpec, Connector, IntegrationConfig, IntegrationKind};

fn is_loopback_host(host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    let h = h
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(&h);
    matches!(h, "127.0.0.1" | "localhost" | "::1")
}

fn extract_host_no_port(host_port: &str) -> &str {
    if host_port.starts_with('[') {
        host_port
            .find(']')
            .map(|idx| &host_port[..=idx])
            .unwrap_or(host_port)
    } else if host_port.eq_ignore_ascii_case("::1") {
        host_port
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    }
}

fn authority_is_loopback(authority: &str) -> bool {
    let host_part = authority
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(authority);
    let hosts: Vec<&str> = host_part
        .split(',')
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .collect();
    !hosts.is_empty()
        && hosts
            .iter()
            .all(|h| is_loopback_host(extract_host_no_port(h)))
}

fn has_query_param(query: &str, key: &str, accepted_values: &[&str]) -> bool {
    query.split('&').any(|pair| {
        let Some((k, v)) = pair.split_once('=') else {
            return false;
        };
        k.eq_ignore_ascii_case(key)
            && accepted_values
                .iter()
                .any(|val| v.eq_ignore_ascii_case(val))
    })
}

/// Require TLS for non-loopback `mongodb://`, `postgres://`, and `postgresql://` URLs.
/// `mongodb+srv://` is always TLS-enabled by specification.
pub fn require_tls_for_remote_url(uri: &str) -> Result<()> {
    let trimmed = uri.trim();
    let (without_frag, _) = trimmed.split_once('#').unwrap_or((trimmed, ""));
    let (before_query, query) = without_frag.split_once('?').unwrap_or((without_frag, ""));
    let lower = before_query.to_ascii_lowercase();

    if lower.starts_with("mongodb+srv://") {
        return Ok(());
    }

    if lower.starts_with("mongodb://") {
        let rest = &before_query["mongodb://".len()..];
        let (authority, _) = rest.split_once('/').unwrap_or((rest, ""));
        if authority_is_loopback(authority) {
            return Ok(());
        }
        if has_query_param(query, "tls", &["true"]) || has_query_param(query, "ssl", &["true"]) {
            return Ok(());
        }
        return Err(KaalError::InvalidInput(
            "remote MongoDB URL must enable TLS (add tls=true or ssl=true, or use mongodb+srv://)"
                .into(),
        ));
    }

    if lower.starts_with("postgres://") || lower.starts_with("postgresql://") {
        let scheme_len = if lower.starts_with("postgresql://") {
            "postgresql://".len()
        } else {
            "postgres://".len()
        };
        let rest = &before_query[scheme_len..];
        let (authority, _) = rest.split_once('/').unwrap_or((rest, ""));
        if authority_is_loopback(authority) {
            return Ok(());
        }
        if has_query_param(query, "sslmode", &["require", "verify-ca", "verify-full"]) {
            return Ok(());
        }
        return Err(KaalError::InvalidInput(
            "remote PostgreSQL URL must require TLS (add sslmode=require, verify-ca, or verify-full)"
                .into(),
        ));
    }

    Ok(())
}

pub struct PostgresConnector {
    name: String,
    connection_string: SecretString,
    max_rows: u32,
}

impl PostgresConnector {
    pub fn new(config: &IntegrationConfig, connection_string: SecretString) -> Result<Self> {
        require_tls_for_remote_url(connection_string.expose())?;
        Ok(Self {
            name: config.name.clone(),
            connection_string,
            max_rows: config
                .setting("max_rows")
                .and_then(|v| v.parse().ok())
                .unwrap_or(100),
        })
    }

    async fn pool(&self) -> Result<sqlx::PgPool> {
        sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .acquire_timeout(Duration::from_secs(10))
            .connect(self.connection_string.expose())
            .await
            .map_err(|e| KaalError::Tool(format!("cannot connect to PostgreSQL: {e}")))
    }
}

fn ensure_read_only(sql: &str) -> Result<()> {
    let normalized = sql.trim_start().to_ascii_lowercase();
    if !(normalized.starts_with("select") || normalized.starts_with("with")) {
        return Err(KaalError::Blocked(
            "only SELECT/WITH queries are allowed by the PostgreSQL connector".into(),
        ));
    }
    for forbidden in [
        "insert ",
        "update ",
        "delete ",
        "drop ",
        "alter ",
        "truncate ",
        "grant ",
        "create ",
    ] {
        if normalized.contains(forbidden) {
            return Err(KaalError::Blocked(format!(
                "query contains `{}`, which is not allowed in read-only mode",
                forbidden.trim()
            )));
        }
    }
    Ok(())
}

#[async_trait]
impl Connector for PostgresConnector {
    fn kind(&self) -> IntegrationKind {
        IntegrationKind::PostgreSql
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn actions(&self) -> Vec<ActionSpec> {
        vec![
            ActionSpec {
                name: "query",
                description: "Run a read-only SQL query and return rows as JSON.",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "sql": {"type": "string"},
                        "limit": {"type": "integer"}
                    },
                    "required": ["sql"]
                }),
                write: false,
            },
            ActionSpec {
                name: "tables",
                description: "List tables in the public schema.",
                input_schema: json!({"type": "object", "properties": {}}),
                write: false,
            },
        ]
    }

    async fn test(&self) -> Result<String> {
        let pool = self.pool().await?;
        let row: (i32,) = sqlx::query_as("SELECT 1")
            .fetch_one(&pool)
            .await
            .map_err(|e| KaalError::Tool(format!("PostgreSQL ping failed: {e}")))?;
        pool.close().await;
        Ok(format!("connected (SELECT {} ok)", row.0))
    }

    async fn execute(&self, action: &str, args: Value) -> Result<Value> {
        match action {
            "query" => {
                let sql = args
                    .get("sql")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| KaalError::InvalidInput("sql is required".into()))?
                    .to_string();
                ensure_read_only(&sql)?;
                let limit = args
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(self.max_rows as u64)
                    .min(self.max_rows as u64);
                let pool = self.pool().await?;
                // The query is user-supplied by design; `ensure_read_only`
                // already rejected anything that is not a single SELECT/WITH.
                let rows = sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
                    .fetch_all(&pool)
                    .await
                    .map_err(|e| KaalError::Tool(format!("query failed: {e}")))?;
                pool.close().await;
                use sqlx::{Column, Row, TypeInfo};
                let mut out = Vec::new();
                for row in rows.into_iter().take(limit as usize) {
                    let mut object = serde_json::Map::new();
                    for (index, column) in row.columns().iter().enumerate() {
                        let name = column.name().to_string();
                        let type_name = column.type_info().name().to_string();
                        let value = match type_name.as_str() {
                            "INT2" | "INT4" => row
                                .try_get::<Option<i32>, _>(index)
                                .ok()
                                .flatten()
                                .map(|v| json!(v)),
                            "INT8" => row
                                .try_get::<Option<i64>, _>(index)
                                .ok()
                                .flatten()
                                .map(|v| json!(v)),
                            "FLOAT4" | "FLOAT8" | "NUMERIC" => row
                                .try_get::<Option<f64>, _>(index)
                                .ok()
                                .flatten()
                                .map(|v| json!(v)),
                            "BOOL" => row
                                .try_get::<Option<bool>, _>(index)
                                .ok()
                                .flatten()
                                .map(|v| json!(v)),
                            "JSON" | "JSONB" => row
                                .try_get::<Option<sqlx::types::Json<Value>>, _>(index)
                                .ok()
                                .flatten()
                                .map(|v| v.0),
                            _ => row
                                .try_get::<Option<String>, _>(index)
                                .ok()
                                .flatten()
                                .map(|v| json!(v)),
                        };
                        object.insert(name, value.unwrap_or(Value::Null));
                    }
                    out.push(Value::Object(object));
                }
                Ok(json!({"rows": out, "count": out.len()}))
            }
            "tables" => {
                let pool = self.pool().await?;
                let rows: Vec<(String,)> = sqlx::query_as(
                    "SELECT table_name FROM information_schema.tables WHERE table_schema = 'public' ORDER BY table_name",
                )
                .fetch_all(&pool)
                .await
                .map_err(|e| KaalError::Tool(format!("listing tables failed: {e}")))?;
                pool.close().await;
                Ok(json!(rows.into_iter().map(|r| r.0).collect::<Vec<_>>()))
            }
            other => Err(KaalError::NotFound(format!(
                "PostgreSQL action `{other}` is not implemented"
            ))),
        }
    }
}

pub struct MongoConnector {
    name: String,
    uri: SecretString,
    database: String,
}

impl MongoConnector {
    pub fn new(config: &IntegrationConfig, uri: SecretString) -> Result<Self> {
        require_tls_for_remote_url(uri.expose())?;
        Ok(Self {
            name: config.name.clone(),
            uri,
            database: config.require_setting("database")?,
        })
    }

    async fn client(&self) -> Result<mongodb::Client> {
        mongodb::Client::with_uri_str(self.uri.expose())
            .await
            .map_err(|e| KaalError::Tool(format!("cannot connect to MongoDB: {e}")))
    }
}

#[async_trait]
impl Connector for MongoConnector {
    fn kind(&self) -> IntegrationKind {
        IntegrationKind::MongoDb
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn actions(&self) -> Vec<ActionSpec> {
        vec![
            ActionSpec {
                name: "find",
                description: "Find documents matching a JSON filter.",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "collection": {"type": "string"},
                        "filter": {"type": "object"},
                        "limit": {"type": "integer"}
                    },
                    "required": ["collection"]
                }),
                write: false,
            },
            ActionSpec {
                name: "insert",
                description: "Insert one document.",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "collection": {"type": "string"},
                        "document": {"type": "object"}
                    },
                    "required": ["collection", "document"]
                }),
                write: true,
            },
            ActionSpec {
                name: "collections",
                description: "List collections in the database.",
                input_schema: json!({"type": "object", "properties": {}}),
                write: false,
            },
        ]
    }

    async fn test(&self) -> Result<String> {
        let client = self.client().await?;
        client
            .database(&self.database)
            .run_command(mongodb::bson::doc! {"ping": 1})
            .await
            .map_err(|e| KaalError::Tool(format!("MongoDB ping failed: {e}")))?;
        Ok(format!("connected to database `{}`", self.database))
    }

    async fn execute(&self, action: &str, args: Value) -> Result<Value> {
        use futures_util::TryStreamExt;
        let client = self.client().await?;
        let database = client.database(&self.database);
        match action {
            "find" => {
                let collection = args
                    .get("collection")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| KaalError::InvalidInput("collection is required".into()))?;
                let filter = args.get("filter").cloned().unwrap_or_else(|| json!({}));
                let filter: mongodb::bson::Document =
                    mongodb::bson::from_slice(&serde_json::to_vec(&filter)?)
                        .map_err(|e| KaalError::InvalidInput(format!("bad filter: {e}")))?;
                let limit = args
                    .get("limit")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(20)
                    .min(100);
                let cursor = database
                    .collection::<mongodb::bson::Document>(collection)
                    .find(filter)
                    .limit(limit)
                    .await
                    .map_err(|e| KaalError::Tool(format!("find failed: {e}")))?;
                let documents: Vec<mongodb::bson::Document> = cursor
                    .try_collect()
                    .await
                    .map_err(|e| KaalError::Tool(format!("cursor failed: {e}")))?;
                let mut out = Vec::new();
                for doc in documents {
                    out.push(serde_json::to_value(doc)?);
                }
                Ok(json!(out))
            }
            "insert" => {
                let collection = args
                    .get("collection")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| KaalError::InvalidInput("collection is required".into()))?;
                let document = args
                    .get("document")
                    .ok_or_else(|| KaalError::InvalidInput("document is required".into()))?;
                let document: mongodb::bson::Document =
                    mongodb::bson::from_slice(&serde_json::to_vec(document)?)
                        .map_err(|e| KaalError::InvalidInput(format!("bad document: {e}")))?;
                let result = database
                    .collection::<mongodb::bson::Document>(collection)
                    .insert_one(document)
                    .await
                    .map_err(|e| KaalError::Tool(format!("insert failed: {e}")))?;
                Ok(json!({"inserted": result.inserted_id.to_string()}))
            }
            "collections" => {
                let names = database
                    .list_collection_names()
                    .await
                    .map_err(|e| KaalError::Tool(format!("listing collections failed: {e}")))?;
                Ok(json!(names))
            }
            other => Err(KaalError::NotFound(format!(
                "MongoDB action `{other}` is not implemented"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_guard_blocks_writes() {
        assert!(ensure_read_only("SELECT * FROM users").is_ok());
        assert!(ensure_read_only("  with x as (select 1) select * from x").is_ok());
        assert!(ensure_read_only("DELETE FROM users").is_err());
        assert!(ensure_read_only("select * from users; drop table users").is_err());
        assert!(ensure_read_only("UPDATE users SET admin = true").is_err());
    }

    #[test]
    fn postgres_connector_requires_a_database_setting() {
        let mut config = IntegrationConfig::new(IntegrationKind::MongoDb, "Mongo");
        assert!(MongoConnector::new(&config, SecretString::new("mongodb://localhost")).is_err());
        config.settings.insert("database".into(), "kaal".into());
        assert!(MongoConnector::new(&config, SecretString::new("mongodb://localhost")).is_ok());
    }

    #[tokio::test]
    async fn postgres_rejects_writes_before_connecting() {
        let config = IntegrationConfig::new(IntegrationKind::PostgreSql, "PG");
        let connector =
            PostgresConnector::new(&config, SecretString::new("postgres://127.0.0.1")).unwrap();
        let error = connector
            .execute("query", json!({"sql": "DELETE FROM t"}))
            .await
            .unwrap_err();
        assert!(matches!(error, KaalError::Blocked(_)));
    }

    #[test]
    fn require_tls_rejects_remote_plaintext() {
        assert!(matches!(
            require_tls_for_remote_url("mongodb://db.example.com:27017/app"),
            Err(KaalError::InvalidInput(_))
        ));
        assert!(matches!(
            require_tls_for_remote_url("mongodb://user:pass@127.0.0.1:27017,db.example.com/app"),
            Err(KaalError::InvalidInput(_))
        ));
        assert!(matches!(
            require_tls_for_remote_url("postgres://user:pass@db.example.com:5432/app"),
            Err(KaalError::InvalidInput(_))
        ));
        assert!(matches!(
            require_tls_for_remote_url("postgresql://db.example.com/app?sslmode=disable"),
            Err(KaalError::InvalidInput(_))
        ));
        assert!(matches!(
            require_tls_for_remote_url("postgresql://db.example.com/app?sslmode=prefer"),
            Err(KaalError::InvalidInput(_))
        ));
    }

    #[test]
    fn require_tls_accepts_remote_tls_srv_and_loopback() {
        // mongodb+srv:// is always TLS
        assert!(
            require_tls_for_remote_url("mongodb+srv://cluster0.example.mongodb.net/app").is_ok()
        );
        // Remote MongoDB with TLS/SSL query param (case-insensitive)
        assert!(require_tls_for_remote_url("mongodb://db.example.com:27017/app?tls=true").is_ok());
        assert!(require_tls_for_remote_url("mongodb://db.example.com/app?SSL=TRUE&w=1").is_ok());
        // Remote Postgres with required sslmode (case-insensitive)
        assert!(
            require_tls_for_remote_url("postgres://db.example.com/app?sslmode=require").is_ok()
        );
        assert!(
            require_tls_for_remote_url("postgresql://db.example.com/app?SSLMODE=VERIFY-CA").is_ok()
        );
        assert!(
            require_tls_for_remote_url("postgresql://db.example.com/app?sslmode=verify-full")
                .is_ok()
        );
        // Loopback plaintext allowed
        assert!(require_tls_for_remote_url("mongodb://127.0.0.1:27017/app").is_ok());
        assert!(require_tls_for_remote_url("mongodb://localhost/app").is_ok());
        assert!(require_tls_for_remote_url("mongodb://[::1]:27017/app").is_ok());
        assert!(require_tls_for_remote_url("postgres://user:pass@localhost:5432/app").is_ok());
        assert!(require_tls_for_remote_url("postgresql://127.0.0.1:5432/app").is_ok());
        assert!(require_tls_for_remote_url("postgres://[::1]:5432/app").is_ok());
        assert!(require_tls_for_remote_url("postgres://::1/app").is_ok());
    }
}
