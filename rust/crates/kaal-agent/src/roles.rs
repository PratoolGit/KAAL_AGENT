//! Specialized agent roles.
//!
//! A role is a named, least-privilege slice of the tool registry plus its own
//! execution limits. Running a task through a role means the model can only
//! see and call the tools that role is allowed to use, which keeps a research
//! task from quietly deleting files or driving the desktop.

use std::sync::Arc;

use kaal_core::{KaalError, PermissionCategory, Result};
use kaal_tools::ToolRegistry;

/// A tool pattern is either an exact name (`fs.read`) or a prefix wildcard
/// (`fs.*`). Anything else is rejected at construction time by the tests.
#[derive(Debug, Clone, Copy)]
pub struct AgentRole {
    pub id: &'static str,
    pub name: &'static str,
    pub tagline: &'static str,
    pub description: &'static str,
    pub tools: &'static [&'static str],
    pub categories: &'static [PermissionCategory],
    pub max_steps: usize,
    pub writes: bool,
}

impl AgentRole {
    /// Does this role allow `tool`?
    pub fn allows(&self, tool: &str) -> bool {
        self.tools
            .iter()
            .any(|pattern| match pattern.strip_suffix(".*") {
                Some(prefix) => {
                    tool.len() > prefix.len()
                        && tool.starts_with(prefix)
                        && tool.as_bytes()[prefix.len()] == b'.'
                }
                None => *pattern == tool,
            })
    }

    /// A registry containing only the tools this role may call. Disabled tools
    /// stay disabled: scoping narrows the registry, it never widens it.
    pub fn scope(&self, registry: &ToolRegistry) -> Arc<ToolRegistry> {
        Arc::new(registry.subset(|name| self.allows(name)))
    }

    /// Tool names this role can actually reach in `registry`.
    pub fn available_tools(&self, registry: &ToolRegistry) -> Vec<String> {
        let mut names: Vec<String> = registry
            .specs()
            .into_iter()
            .map(|spec| spec.name)
            .filter(|name| self.allows(name))
            .collect();
        names.sort();
        names
    }

    /// Category list as stable strings, for the API and the UI.
    pub fn category_names(&self) -> Vec<&'static str> {
        self.categories.iter().map(|c| c.as_str()).collect()
    }
}

macro_rules! role {
    (
        id: $id:expr, name: $name:expr, tagline: $tagline:expr, description: $desc:expr,
        tools: [$($tool:expr),* $(,)?], categories: [$($cat:ident),* $(,)?],
        max_steps: $steps:expr, writes: $writes:expr $(,)?
    ) => {
        AgentRole {
            id: $id,
            name: $name,
            tagline: $tagline,
            description: $desc,
            tools: &[$($tool),*],
            categories: &[$(PermissionCategory::$cat),*],
            max_steps: $steps,
            writes: $writes,
        }
    };
}

/// The built-in roles. They are ordered from least to most invasive.
pub const ROLES: &[AgentRole] = &[
    role!(
        id: "planner",
        name: "Planning Agent",
        tagline: "Decompose a goal into ordered steps",
        description: "Turns an objective into a plan and flags dependencies and risks. \
                      It can look at memory and the workspace but never changes anything.",
        tools: ["memory.search", "fs.list", "fs.read", "time.now"],
        categories: [ReadOnly],
        max_steps: 8,
        writes: false,
    ),
    role!(
        id: "research",
        name: "Research Agent",
        tagline: "Gather facts from the web and memory",
        description: "Reads pages, searches memory and summarises findings with sources. \
                      It cannot write files or control the machine.",
        tools: ["web.fetch", "memory.search", "memory.save", "fs.read", "fs.list", "time.now"],
        categories: [ReadOnly],
        max_steps: 12,
        writes: false,
    ),
    role!(
        id: "verifier",
        name: "Verification Agent",
        tagline: "Check that work actually happened",
        description: "Inspects files, runs tests and build commands, and reports evidence \
                      instead of trusting a previous agent's claim.",
        tools: ["fs.read", "fs.list", "shell.exec", "memory.search", "time.now"],
        categories: [ReadOnly, FileModify],
        max_steps: 10,
        writes: false,
    ),
    role!(
        id: "files",
        name: "File Agent",
        tagline: "Organise and edit files",
        description: "Reads, writes and lists files inside the workspace sandbox.",
        tools: ["fs.*", "memory.search", "time.now"],
        categories: [ReadOnly, FileModify],
        max_steps: 14,
        writes: true,
    ),
    role!(
        id: "coding",
        name: "Coding Agent",
        tagline: "Write code, run builds and tests",
        description: "Edits source files and runs shell commands such as builds and tests. \
                      Destructive commands still require approval.",
        tools: ["fs.*", "shell.exec", "memory.search", "memory.save", "web.fetch", "clipboard.*", "time.now"],
        categories: [ReadOnly, FileModify, Admin],
        max_steps: 20,
        writes: true,
    ),
    role!(
        id: "browser",
        name: "Browser Agent",
        tagline: "Drive KAAL's isolated browser",
        description: "Navigates, reads pages, clicks and fills forms in a dedicated browser \
                      profile. It never touches saved browser passwords.",
        tools: ["browser.*", "web.fetch", "memory.search", "memory.save", "time.now"],
        categories: [ReadOnly],
        max_steps: 16,
        writes: false,
    ),
    role!(
        id: "computer",
        name: "Computer-Use Agent",
        tagline: "Operate the Windows desktop",
        description: "Takes screenshots, reads windows through UI Automation and performs \
                      approved mouse and keyboard actions.",
        tools: ["computer.*", "memory.search", "time.now"],
        categories: [Screenshot, ReadOnly, InputControl, AppLaunch],
        max_steps: 18,
        writes: false,
    ),
    role!(
        id: "data",
        name: "Data Agent",
        tagline: "Inspect data and compute answers",
        description: "Reads files, runs read-only shell pipelines and summarises results.",
        tools: ["fs.read", "fs.list", "shell.exec", "memory.search", "memory.save", "time.now"],
        categories: [ReadOnly, FileModify],
        max_steps: 14,
        writes: false,
    ),
    role!(
        id: "automation",
        name: "Automation Agent",
        tagline: "Build and repair workflows",
        description: "Writes files and runs commands to assemble repeatable workflows that \
                      the scheduler can then run unattended.",
        tools: ["fs.*", "shell.exec", "web.fetch", "memory.*", "time.now"],
        categories: [ReadOnly, FileModify, Admin],
        max_steps: 16,
        writes: true,
    ),
];

pub fn role(id: &str) -> Option<&'static AgentRole> {
    ROLES.iter().find(|role| role.id == id)
}

pub fn require(id: &str) -> Result<&'static AgentRole> {
    role(id).ok_or_else(|| KaalError::InvalidInput(format!("unknown agent role `{id}`")))
}

/// Scope a registry for an optional role. `None` keeps the full registry, which
/// is what the plain assistant uses.
pub fn scope_registry(registry: &ToolRegistry, role_id: Option<&str>) -> Result<Arc<ToolRegistry>> {
    match role_id {
        None => Ok(Arc::new(registry.subset(|_| true))),
        Some(id) => Ok(require(id)?.scope(registry)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kaal_tools::builtin::builtin_tools;

    fn registry() -> ToolRegistry {
        let registry = ToolRegistry::default();
        registry.register_all(builtin_tools());
        registry
    }

    #[test]
    fn role_ids_are_unique_and_patterns_are_valid() {
        let mut seen = std::collections::BTreeSet::new();
        for role in ROLES {
            assert!(seen.insert(role.id), "duplicate role id {}", role.id);
            for pattern in role.tools {
                assert!(
                    pattern.contains('.') || *pattern == "*",
                    "tool pattern `{pattern}` is not namespaced"
                );
                assert!(
                    !pattern.contains('*') || pattern.ends_with(".*"),
                    "only trailing wildcards are supported: `{pattern}`"
                );
            }
        }
    }

    #[test]
    fn exact_and_wildcard_patterns_match_expected_tools() {
        let files = role("files").unwrap();
        assert!(files.allows("fs.read"));
        assert!(files.allows("fs.write"));
        assert!(!files.allows("shell.exec"));
        assert!(!files.allows("fsx.read"));

        let research = role("research").unwrap();
        assert!(research.allows("web.fetch"));
        assert!(!research.allows("fs.write"));
    }

    #[test]
    fn scoping_hides_tools_from_the_model() {
        let base = registry();
        let scoped = role("research").unwrap().scope(&base);
        let names: Vec<String> = scoped.specs().into_iter().map(|s| s.name).collect();
        assert!(names.contains(&"web.fetch".to_string()));
        assert!(!names.contains(&"shell.exec".to_string()));
        assert!(scoped.schemas().iter().all(|s| s.name != "fs.write"));
        assert!(base.specs().len() > scoped.specs().len());
    }

    #[test]
    fn write_roles_are_the_only_ones_with_fs_write() {
        let base = registry();
        for role in ROLES {
            let tools = role.available_tools(&base);
            let writes = tools.iter().any(|t| t == "fs.write");
            assert_eq!(writes, role.writes, "{} write flag is wrong", role.id);
        }
    }

    #[test]
    fn unknown_roles_are_rejected_with_a_clear_error() {
        let error = match scope_registry(&registry(), Some("nope")) {
            Ok(_) => panic!("unknown role was accepted"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("unknown agent role"));
        assert!(scope_registry(&registry(), None).is_ok());
    }
}
