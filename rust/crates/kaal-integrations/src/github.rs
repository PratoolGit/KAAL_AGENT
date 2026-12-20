//! GitHub REST connector.

use std::sync::Arc;

use async_trait::async_trait;
use kaal_core::{HttpTransport, KaalError, Result};
use kaal_security::SecretString;
use serde_json::{Value, json};

use crate::{ActionSpec, ApiClient, Connector, IntegrationKind};

pub struct GitHubConnector {
    api: ApiClient,
    name: String,
    token: SecretString,
}

impl GitHubConnector {
    pub fn new(
        http: Arc<dyn HttpTransport>,
        name: String,
        token: SecretString,
        base_url: String,
    ) -> Self {
        Self {
            api: ApiClient::new(http, base_url),
            name,
            token,
        }
    }

    fn headers(&self) -> Vec<(String, String)> {
        vec![
            (
                "authorization".into(),
                format!("Bearer {}", self.token.expose()),
            ),
            ("accept".into(), "application/vnd.github+json".into()),
            ("x-github-api-version".into(), "2022-11-28".into()),
            ("user-agent".into(), "KAAL".into()),
        ]
    }

    fn repo_path(args: &Value) -> Result<String> {
        let owner = args
            .get("owner")
            .and_then(|v| v.as_str())
            .ok_or_else(|| KaalError::InvalidInput("owner is required".into()))?;
        let repo = args
            .get("repo")
            .and_then(|v| v.as_str())
            .ok_or_else(|| KaalError::InvalidInput("repo is required".into()))?;
        Ok(format!("/repos/{owner}/{repo}"))
    }
}

#[async_trait]
impl Connector for GitHubConnector {
    fn kind(&self) -> IntegrationKind {
        IntegrationKind::GitHub
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn actions(&self) -> Vec<ActionSpec> {
        vec![
            ActionSpec {
                name: "get_repo",
                description: "Get repository metadata.",
                input_schema: json!({
                    "type": "object",
                    "properties": {"owner": {"type": "string"}, "repo": {"type": "string"}},
                    "required": ["owner", "repo"]
                }),
                write: false,
            },
            ActionSpec {
                name: "list_issues",
                description: "List issues in a repository.",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "owner": {"type": "string"},
                        "repo": {"type": "string"},
                        "state": {"type": "string", "enum": ["open", "closed", "all"]}
                    },
                    "required": ["owner", "repo"]
                }),
                write: false,
            },
            ActionSpec {
                name: "create_issue",
                description: "Open a new issue.",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "owner": {"type": "string"},
                        "repo": {"type": "string"},
                        "title": {"type": "string"},
                        "body": {"type": "string"}
                    },
                    "required": ["owner", "repo", "title"]
                }),
                write: true,
            },
            ActionSpec {
                name: "list_pull_requests",
                description: "List pull requests.",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "owner": {"type": "string"},
                        "repo": {"type": "string"},
                        "state": {"type": "string", "enum": ["open", "closed", "all"]}
                    },
                    "required": ["owner", "repo"]
                }),
                write: false,
            },
            ActionSpec {
                name: "get_file",
                description: "Read a file from a repository.",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "owner": {"type": "string"},
                        "repo": {"type": "string"},
                        "path": {"type": "string"}
                    },
                    "required": ["owner", "repo", "path"]
                }),
                write: false,
            },
        ]
    }

    async fn test(&self) -> Result<String> {
        let user = self.api.get("/user", &self.headers()).await?;
        Ok(format!(
            "authenticated as {}",
            user.get("login")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
        ))
    }

    async fn execute(&self, action: &str, args: Value) -> Result<Value> {
        match action {
            "get_repo" => {
                let path = Self::repo_path(&args)?;
                self.api.get(&path, &self.headers()).await
            }
            "list_issues" => {
                let path = Self::repo_path(&args)?;
                let state = args.get("state").and_then(|v| v.as_str()).unwrap_or("open");
                self.api
                    .get(
                        &format!("{path}/issues?state={state}&per_page=30"),
                        &self.headers(),
                    )
                    .await
            }
            "create_issue" => {
                let path = format!("{}/issues", Self::repo_path(&args)?);
                let body = json!({
                    "title": args.get("title").and_then(|v| v.as_str()).unwrap_or(""),
                    "body": args.get("body").and_then(|v| v.as_str()).unwrap_or("")
                });
                self.api
                    .send_json("POST", &path, body, &self.headers())
                    .await
            }
            "list_pull_requests" => {
                let path = Self::repo_path(&args)?;
                let state = args.get("state").and_then(|v| v.as_str()).unwrap_or("open");
                self.api
                    .get(
                        &format!("{path}/pulls?state={state}&per_page=30"),
                        &self.headers(),
                    )
                    .await
            }
            "get_file" => {
                let repo = Self::repo_path(&args)?;
                let file = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| KaalError::InvalidInput("path is required".into()))?;
                let response = self
                    .api
                    .get(&format!("{repo}/contents/{file}"), &self.headers())
                    .await?;
                if let Some(encoded) = response.get("content").and_then(|v| v.as_str()) {
                    use base64::Engine;
                    let cleaned: String = encoded.chars().filter(|c| !c.is_whitespace()).collect();
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(cleaned)
                        .map_err(|e| KaalError::Tool(format!("cannot decode file: {e}")))?;
                    return Ok(json!({
                        "path": file,
                        "text": String::from_utf8_lossy(&bytes),
                        "size": bytes.len()
                    }));
                }
                Ok(response)
            }
            other => Err(KaalError::NotFound(format!(
                "GitHub action `{other}` is not implemented"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kaal_ai::testing::{MockResponse, MockTransport};

    #[tokio::test]
    async fn lists_issues_with_auth() {
        let transport = MockTransport::new(vec![MockResponse::json(json!([
            {"number": 1, "title": "Bug", "state": "open"}
        ]))]);
        let connector = GitHubConnector::new(
            transport.clone(),
            "GitHub".into(),
            SecretString::new("ghp_test"),
            "https://api.github.com".into(),
        );
        let issues = connector
            .execute(
                "list_issues",
                json!({"owner": "PratoolGit", "repo": "KAAL"}),
            )
            .await
            .unwrap();
        assert_eq!(issues[0]["title"], "Bug");
        let request: kaal_core::http::HttpRequest = transport.last_request().unwrap();
        assert!(request.url.contains("/repos/PratoolGit/KAAL/issues"));
        assert_eq!(
            request.headers.get("authorization").unwrap(),
            "Bearer ghp_test"
        );
        assert_eq!(
            request.headers.get("x-github-api-version").unwrap(),
            "2022-11-28"
        );
    }

    #[tokio::test]
    async fn create_issue_posts_json() {
        let transport = MockTransport::new(vec![MockResponse::json(json!({"number": 7}))]);
        let connector = GitHubConnector::new(
            transport.clone(),
            "GitHub".into(),
            SecretString::new("t"),
            "https://api.github.com".into(),
        );
        let created = connector
            .execute(
                "create_issue",
                json!({"owner": "o", "repo": "r", "title": "Hello", "body": "World"}),
            )
            .await
            .unwrap();
        assert_eq!(created["number"], 7);
        let body = transport.last_body().unwrap();
        assert_eq!(body["title"], "Hello");
        assert_eq!(transport.last_request().unwrap().method, "POST");
    }

    #[tokio::test]
    async fn decodes_file_contents() {
        let transport = MockTransport::new(vec![MockResponse::json(json!({
            "content": "aGVsbG8gd29ybGQ=\n"
        }))]);
        let connector = GitHubConnector::new(
            transport,
            "GitHub".into(),
            SecretString::new("t"),
            "https://api.github.com".into(),
        );
        let file = connector
            .execute(
                "get_file",
                json!({"owner": "o", "repo": "r", "path": "README.md"}),
            )
            .await
            .unwrap();
        assert_eq!(file["text"], "hello world");
    }

    #[tokio::test]
    async fn test_reports_the_account() {
        let transport =
            MockTransport::new(vec![MockResponse::json(json!({"login": "PratoolGit"}))]);
        let connector = GitHubConnector::new(
            transport,
            "GitHub".into(),
            SecretString::new("t"),
            "https://api.github.com".into(),
        );
        assert!(connector.test().await.unwrap().contains("PratoolGit"));
    }
}
