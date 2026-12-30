//! Permission policy: decides whether a tool invocation may run, must be
//! approved, or is blocked outright. Model output can never grant itself
//! access; only stored rules and explicit user approvals do.

use std::collections::BTreeMap;

use kaal_core::{
    ApprovalStatus, KaalError, PermissionCategory, PermissionDecision, PermissionRule, Result,
    RiskLevel,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum Verdict {
    Allow { reason: String },
    Ask { reason: String, risk: RiskLevel },
    Deny { reason: String },
}

impl Verdict {
    pub fn is_allowed(&self) -> bool {
        matches!(self, Verdict::Allow { .. })
    }

    pub fn needs_approval(&self) -> bool {
        matches!(self, Verdict::Ask { .. })
    }

    pub fn reason(&self) -> &str {
        match self {
            Verdict::Allow { reason } | Verdict::Ask { reason, .. } | Verdict::Deny { reason } => {
                reason
            }
        }
    }
}

/// Simple glob matcher: `*` matches any run of characters, `?` exactly one.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi].eq_ignore_ascii_case(&t[ti])) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ti));
            pi += 1;
        } else if let Some((sp, st)) = star {
            pi = sp + 1;
            ti = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Canonical JSON: object keys sorted recursively so equal actions hash equally.
pub fn canonical_json(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut sorted = BTreeMap::new();
            for (k, v) in map {
                sorted.insert(k.clone(), canonical_json(v));
            }
            let inner: Vec<String> = sorted
                .into_iter()
                .map(|(k, v)| format!("{}:{}", serde_json::to_string(&k).unwrap_or_default(), v))
                .collect();
            format!("{{{}}}", inner.join(","))
        }
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(canonical_json).collect();
            format!("[{}]", inner.join(","))
        }
        other => other.to_string(),
    }
}

/// Bind an approval to exactly one tool invocation.
pub fn action_hash(tool: &str, arguments: &Value) -> String {
    let mut hasher = Sha256::new();
    hasher.update(tool.as_bytes());
    hasher.update(b"\x00");
    hasher.update(canonical_json(arguments).as_bytes());
    hex::encode(hasher.finalize())
}

static DESTRUCTIVE_PATTERNS: once_cell::sync::Lazy<Vec<Regex>> = once_cell::sync::Lazy::new(|| {
    [
        r"(?i)\brm\s+(-[a-z]*[rf][a-z]*\s+)+",
        r"(?i)\brmdir\s+/s\b",
        r"(?i)\bdel\s+/[fsq]\b",
        r"(?i)\bformat\s+[a-z]:",
        r"(?i)\bdiskpart\b",
        r"(?i)\bshutdown\b",
        r"(?i)\bmkfs(\.|\s)",
        r"(?i)\bdd\s+if=",
        r"(?i)remove-item\b.*-recurse",
        r"(?i)\breg\s+delete\b",
        r"(?i)\bnet\s+user\b.*\/delete",
        r"(?i):\(\)\s*\{\s*:\|:&\s*\};:",
    ]
    .iter()
    .map(|pattern| Regex::new(pattern).expect("static destructive command regex is valid"))
    .collect()
});

/// Heuristic used before asking the user: destructive shell commands are never
/// auto-approved, regardless of autonomy level.
pub fn is_destructive_command(command: &str) -> bool {
    DESTRUCTIVE_PATTERNS.iter().any(|re| re.is_match(command))
}

#[derive(Debug, Clone)]
pub struct PermissionPolicy {
    rules: Vec<PermissionRule>,
    autonomy_level: u8,
}

impl PermissionPolicy {
    pub fn new(rules: Vec<PermissionRule>, autonomy_level: u8) -> Self {
        Self {
            rules,
            autonomy_level: autonomy_level.min(3),
        }
    }

    /// Rules a fresh install starts with. Read-only work is allowed, anything
    /// that changes the machine asks, and destructive commands are denied.
    pub fn default_for(autonomy_level: u8) -> Self {
        let allow = |category, pattern: &str| {
            PermissionRule::new(category, pattern, PermissionDecision::Allow)
        };
        let ask = |category, pattern: &str| {
            PermissionRule::new(category, pattern, PermissionDecision::Ask)
        };
        let deny = |category, pattern: &str| {
            PermissionRule::new(category, pattern, PermissionDecision::Deny)
        };

        let rules = vec![
            allow(PermissionCategory::ReadOnly, "*"),
            allow(PermissionCategory::Voice, "*"),
            allow(PermissionCategory::Network, "*"),
            ask(PermissionCategory::Screenshot, "*"),
            ask(PermissionCategory::FileModify, "*"),
            ask(PermissionCategory::AppLaunch, "*"),
            ask(PermissionCategory::InputControl, "*"),
            ask(PermissionCategory::Shell, "*"),
            ask(PermissionCategory::Browser, "*"),
            ask(PermissionCategory::Mcp, "*"),
            ask(PermissionCategory::Admin, "*"),
            ask(PermissionCategory::SecretAccess, "*"),
            deny(PermissionCategory::Shell, "*rm -rf*"),
            deny(PermissionCategory::Shell, "*rm -fr*"),
            deny(PermissionCategory::Shell, "*format *"),
            deny(PermissionCategory::Shell, "*diskpart*"),
            deny(PermissionCategory::Shell, "*shutdown*"),
            deny(PermissionCategory::Shell, "*Remove-Item*-Recurse*"),
            deny(PermissionCategory::Admin, "*disable-defender*"),
        ];
        Self::new(rules, autonomy_level)
    }

    pub fn rules(&self) -> &[PermissionRule] {
        &self.rules
    }

    pub fn set_rules(&mut self, rules: Vec<PermissionRule>) {
        self.rules = rules;
    }

    pub fn autonomy_level(&self) -> u8 {
        self.autonomy_level
    }

    pub fn set_autonomy_level(&mut self, level: u8) {
        self.autonomy_level = level.min(3);
    }

    /// Decide on a single invocation.
    ///
    /// `subject` is what rules match: the tool name for most tools, or the
    /// command/path for shell and filesystem tools.
    pub fn evaluate(
        &self,
        category: PermissionCategory,
        subject: &str,
        risk: RiskLevel,
    ) -> Verdict {
        let matches: Vec<&PermissionRule> = self
            .rules
            .iter()
            .filter(|rule| rule.category == category)
            .filter(|rule| glob_match(&rule.pattern, subject))
            .collect();

        if let Some(_rule) = matches
            .iter()
            .find(|rule| rule.decision == PermissionDecision::Deny)
        {
            return Verdict::Deny {
                reason: format!("`{subject}` matches a deny rule for {}", category.as_str()),
            };
        }

        // Critical categories always require an explicit click, even when a
        // broad allow rule exists.
        let always_ask = matches!(
            category,
            PermissionCategory::Admin | PermissionCategory::SecretAccess
        );

        if let Some(_rule) = matches
            .iter()
            .find(|rule| rule.decision == PermissionDecision::Allow)
        {
            if !always_ask {
                return Verdict::Allow {
                    reason: format!("allowed by rule `{}`", _rule.pattern),
                };
            }
        }

        // An explicit Ask rule means "not pre-approved": fall through to the
        // risk/autonomy policy so higher autonomy levels can act without a
        // prompt while Admin and SecretAccess still always ask.
        if matches
            .iter()
            .any(|rule| rule.decision == PermissionDecision::Ask)
        {
            return match self.default_verdict(category, subject, risk) {
                Verdict::Allow { .. } => Verdict::Allow {
                    reason: format!(
                        "{} access permitted by autonomy level {}",
                        category.as_str(),
                        self.autonomy_level
                    ),
                },
                other => other,
            };
        }

        self.default_verdict(category, subject, risk)
    }

    fn default_verdict(
        &self,
        category: PermissionCategory,
        _subject: &str,
        risk: RiskLevel,
    ) -> Verdict {
        if matches!(
            category,
            PermissionCategory::Admin | PermissionCategory::SecretAccess
        ) {
            return Verdict::Ask {
                reason: format!("{} access always requires approval", category.as_str()),
                risk: RiskLevel::Critical,
            };
        }
        match risk {
            RiskLevel::Low => Verdict::Allow {
                reason: "low-risk operation".into(),
            },
            RiskLevel::Medium => {
                if self.autonomy_level >= 2 {
                    Verdict::Allow {
                        reason: "medium-risk operation permitted by autonomy level".into(),
                    }
                } else {
                    Verdict::Ask {
                        reason: "medium-risk operation needs approval".into(),
                        risk,
                    }
                }
            }
            RiskLevel::High => {
                if self.autonomy_level >= 3 {
                    Verdict::Allow {
                        reason: "high-risk operation permitted by full autonomy".into(),
                    }
                } else {
                    Verdict::Ask {
                        reason: "high-risk operation needs approval".into(),
                        risk,
                    }
                }
            }
            RiskLevel::Critical => Verdict::Ask {
                reason: "critical operation needs approval".into(),
                risk,
            },
        }
    }

    /// Evaluate a concrete tool invocation, applying extra guards for shell
    /// commands and filesystem writes.
    pub fn evaluate_tool(
        &self,
        tool: &str,
        category: PermissionCategory,
        risk: RiskLevel,
        arguments: &Value,
    ) -> Verdict {
        let app_launch_subject: String;
        let subject = match category {
            PermissionCategory::Shell => arguments
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or(tool),
            PermissionCategory::FileModify | PermissionCategory::ReadOnly => arguments
                .get("path")
                .and_then(|v| v.as_str())
                .unwrap_or(tool),
            PermissionCategory::AppLaunch => {
                if let Some(target) = arguments.get("target").and_then(|v| v.as_str()) {
                    let extra_args = arguments.get("args").and_then(|v| match v {
                        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
                        Value::Array(items) => {
                            let joined: Vec<&str> = items
                                .iter()
                                .filter_map(|item| item.as_str())
                                .filter(|s| !s.is_empty())
                                .collect();
                            if joined.is_empty() {
                                None
                            } else {
                                Some(joined.join(" "))
                            }
                        }
                        _ => None,
                    });
                    app_launch_subject = match extra_args {
                        Some(args) => format!("{target} {args}"),
                        None => target.to_string(),
                    };
                    &app_launch_subject
                } else {
                    tool
                }
            }
            PermissionCategory::InputControl => arguments
                .get("keys")
                .and_then(|v| v.as_str())
                .or_else(|| arguments.get("text").and_then(|v| v.as_str()))
                .or_else(|| arguments.get("name").and_then(|v| v.as_str()))
                .unwrap_or(tool),
            PermissionCategory::Browser => arguments
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or(tool),
            _ => tool,
        };

        if category == PermissionCategory::Shell && is_destructive_command(subject) {
            return Verdict::Deny {
                reason: "destructive shell command blocked by policy".into(),
            };
        }

        self.evaluate(category, subject, risk)
    }
}

/// Tracks pending approvals so a decision applies to exactly one hashed action.
#[derive(Debug, Default)]
pub struct ApprovalRegistry {
    pending: std::sync::Mutex<BTreeMap<String, kaal_core::ApprovalRequest>>,
}

impl ApprovalRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn request(
        &self,
        tool: &str,
        arguments: &Value,
        category: PermissionCategory,
        risk: RiskLevel,
        summary: impl Into<String>,
    ) -> kaal_core::ApprovalRequest {
        let approval = kaal_core::ApprovalRequest {
            id: kaal_core::ApprovalId::new(),
            task_id: None,
            step_id: None,
            tool: tool.to_string(),
            arguments: arguments.clone(),
            category,
            risk,
            summary: summary.into(),
            action_hash: action_hash(tool, arguments),
            status: ApprovalStatus::Pending,
            created_at: chrono::Utc::now(),
            decided_at: None,
        };
        self.pending
            .lock()
            .expect("approval registry poisoned")
            .insert(approval.id.to_string(), approval.clone());
        approval
    }

    /// Approve a pending request. Returns the approved request only when the
    /// hash still matches the action that was shown to the user.
    pub fn approve(
        &self,
        approval_id: &str,
        tool: &str,
        arguments: &Value,
    ) -> Result<kaal_core::ApprovalRequest> {
        let mut pending = self.pending.lock().expect("approval registry poisoned");
        let entry = pending
            .get_mut(approval_id)
            .ok_or_else(|| KaalError::NotFound(format!("approval {approval_id} not found")))?;
        if entry.status != ApprovalStatus::Pending {
            return Err(KaalError::Blocked(format!(
                "approval {approval_id} is already {}",
                entry.status.as_str()
            )));
        }
        if entry.action_hash != action_hash(tool, arguments) {
            return Err(KaalError::Blocked(
                "approved action does not match the requested action".into(),
            ));
        }
        entry.status = ApprovalStatus::Approved;
        entry.decided_at = Some(chrono::Utc::now());
        Ok(entry.clone())
    }

    pub fn deny(&self, approval_id: &str) -> Result<()> {
        let mut pending = self.pending.lock().expect("approval registry poisoned");
        let entry = pending
            .get_mut(approval_id)
            .ok_or_else(|| KaalError::NotFound(format!("approval {approval_id} not found")))?;
        entry.status = ApprovalStatus::Denied;
        entry.decided_at = Some(chrono::Utc::now());
        Ok(())
    }

    pub fn pending(&self) -> Vec<kaal_core::ApprovalRequest> {
        self.pending
            .lock()
            .expect("approval registry poisoned")
            .values()
            .filter(|a| a.status == ApprovalStatus::Pending)
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn glob_matching() {
        assert!(glob_match("*", "anything"));
        assert!(glob_match("shell.*", "shell.exec"));
        assert!(glob_match("*rm -rf*", "sudo rm -rf /"));
        assert!(!glob_match("shell.*", "memory.save"));
        assert!(glob_match("a?c", "abc"));
    }

    #[test]
    fn canonical_json_sorts_keys() {
        let a = json!({"b": 1, "a": {"d": 2, "c": 3}});
        let b = json!({"a": {"c": 3, "d": 2}, "b": 1});
        assert_eq!(canonical_json(&a), canonical_json(&b));
        assert_eq!(action_hash("t", &a), action_hash("t", &b));
    }

    #[test]
    fn destructive_commands_are_blocked() {
        let policy = PermissionPolicy::default_for(3);
        let verdict = policy.evaluate_tool(
            "shell.exec",
            PermissionCategory::Shell,
            RiskLevel::High,
            &json!({"command": "rm -rf /"}),
        );
        assert!(matches!(verdict, Verdict::Deny { .. }));
        let allowed = policy.evaluate_tool(
            "shell.exec",
            PermissionCategory::Shell,
            RiskLevel::High,
            &json!({"command": "git status"}),
        );
        assert!(allowed.is_allowed(), "full autonomy may run safe commands");

        let cautious = PermissionPolicy::default_for(1).evaluate_tool(
            "shell.exec",
            PermissionCategory::Shell,
            RiskLevel::High,
            &json!({"command": "git status"}),
        );
        assert!(matches!(cautious, Verdict::Ask { .. }));
    }

    #[test]
    fn read_only_tools_are_allowed_by_default() {
        let policy = PermissionPolicy::default_for(1);
        let verdict = policy.evaluate(PermissionCategory::ReadOnly, "fs.read", RiskLevel::Low);
        assert!(verdict.is_allowed());
    }

    #[test]
    fn admin_always_asks_even_with_allow_rule() {
        let mut policy = PermissionPolicy::default_for(3);
        policy.rules.push(PermissionRule::new(
            PermissionCategory::Admin,
            "*",
            PermissionDecision::Allow,
        ));
        let verdict = policy.evaluate(PermissionCategory::Admin, "registry.write", RiskLevel::Low);
        assert!(verdict.needs_approval());
    }

    #[test]
    fn autonomy_changes_medium_risk_outcome() {
        let strict = PermissionPolicy::new(vec![], 0);
        let relaxed = PermissionPolicy::new(vec![], 2);
        assert!(
            strict
                .evaluate(PermissionCategory::FileModify, "x", RiskLevel::Medium)
                .needs_approval()
        );
        assert!(
            relaxed
                .evaluate(PermissionCategory::FileModify, "x", RiskLevel::Medium)
                .is_allowed()
        );
    }

    #[test]
    fn approval_is_bound_to_exact_action() {
        let registry = ApprovalRegistry::new();
        let args = json!({"command": "echo hi"});
        let request = registry.request(
            "shell.exec",
            &args,
            PermissionCategory::Shell,
            RiskLevel::High,
            "run echo",
        );
        let tampered = json!({"command": "echo bye"});
        assert!(
            registry
                .approve(&request.id.to_string(), "shell.exec", &tampered)
                .is_err()
        );
        let approved = registry
            .approve(&request.id.to_string(), "shell.exec", &args)
            .unwrap();
        assert_eq!(approved.status, ApprovalStatus::Approved);
        assert!(
            registry
                .approve(&request.id.to_string(), "shell.exec", &args)
                .is_err()
        );
    }

    #[test]
    fn argument_scoped_deny_rules_for_app_launch_input_and_browser() {
        let policy = PermissionPolicy::new(
            vec![
                PermissionRule::new(
                    PermissionCategory::AppLaunch,
                    "*powershell*-encodedcommand*",
                    PermissionDecision::Deny,
                ),
                PermissionRule::new(
                    PermissionCategory::AppLaunch,
                    "*regedit*",
                    PermissionDecision::Deny,
                ),
                PermissionRule::new(
                    PermissionCategory::InputControl,
                    "*ctrl+alt+del*",
                    PermissionDecision::Deny,
                ),
                PermissionRule::new(
                    PermissionCategory::InputControl,
                    "*secret-token*",
                    PermissionDecision::Deny,
                ),
                PermissionRule::new(
                    PermissionCategory::InputControl,
                    "*danger_btn*",
                    PermissionDecision::Deny,
                ),
                PermissionRule::new(
                    PermissionCategory::Browser,
                    "https://evil.example/*",
                    PermissionDecision::Deny,
                ),
            ],
            3,
        );

        // AppLaunch: target only and target + args joined
        assert!(matches!(
            policy.evaluate_tool(
                "app.launch",
                PermissionCategory::AppLaunch,
                RiskLevel::Medium,
                &json!({"target": "regedit.exe"}),
            ),
            Verdict::Deny { .. }
        ));
        assert!(matches!(
            policy.evaluate_tool(
                "app.launch",
                PermissionCategory::AppLaunch,
                RiskLevel::Medium,
                &json!({"target": "powershell.exe", "args": ["-EncodedCommand", "AAAA"]}),
            ),
            Verdict::Deny { .. }
        ));
        assert!(
            policy
                .evaluate_tool(
                    "app.launch",
                    PermissionCategory::AppLaunch,
                    RiskLevel::Medium,
                    &json!({"target": "notepad.exe"}),
                )
                .is_allowed()
        );

        // InputControl: keys, text, name
        assert!(matches!(
            policy.evaluate_tool(
                "input.hotkey",
                PermissionCategory::InputControl,
                RiskLevel::Medium,
                &json!({"keys": "ctrl+alt+del"}),
            ),
            Verdict::Deny { .. }
        ));
        assert!(matches!(
            policy.evaluate_tool(
                "input.type",
                PermissionCategory::InputControl,
                RiskLevel::Medium,
                &json!({"text": "my secret-token here"}),
            ),
            Verdict::Deny { .. }
        ));
        assert!(matches!(
            policy.evaluate_tool(
                "input.click",
                PermissionCategory::InputControl,
                RiskLevel::Medium,
                &json!({"name": "danger_btn"}),
            ),
            Verdict::Deny { .. }
        ));
        assert!(
            policy
                .evaluate_tool(
                    "input.type",
                    PermissionCategory::InputControl,
                    RiskLevel::Medium,
                    &json!({"text": "hello world"}),
                )
                .is_allowed()
        );

        // Browser: url
        assert!(matches!(
            policy.evaluate_tool(
                "browser.open",
                PermissionCategory::Browser,
                RiskLevel::Medium,
                &json!({"url": "https://evil.example/payload"}),
            ),
            Verdict::Deny { .. }
        ));
        assert!(
            policy
                .evaluate_tool(
                    "browser.open",
                    PermissionCategory::Browser,
                    RiskLevel::Medium,
                    &json!({"url": "https://docs.example/guide"}),
                )
                .is_allowed()
        );
    }
}
