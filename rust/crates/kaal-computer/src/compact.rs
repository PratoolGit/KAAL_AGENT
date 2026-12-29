//! Compact representation of UI Automation trees with deterministic short IDs
//! and structural diffing for low-token model prompts.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{UiBounds, UiNode};

/// Compact, prompt-friendly node derived from a [`UiNode`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactUiNode {
    /// Short sequential identifier (`e1`, `e2`, ...) assigned in traversal order.
    pub id: String,
    /// Stable identity key used to correlate nodes across snapshots.
    pub key: String,
    pub control_type: String,
    pub name: String,
    pub automation_id: String,
    pub bounds: Option<UiBounds>,
    pub depth: usize,
}

/// Pair representing a node whose observable fields changed between snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiNodeChange {
    pub before: CompactUiNode,
    pub after: CompactUiNode,
}

/// Structural diff between two compacted UI trees.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiDiff {
    pub added: Vec<CompactUiNode>,
    pub removed: Vec<CompactUiNode>,
    pub changed: Vec<UiNodeChange>,
}

impl UiDiff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

/// Compact a [`UiNode`] tree into a flat list of meaningful controls with
/// deterministic short IDs (`e1..eN`) and stable diff keys.
///
/// Unnamed structural wrappers with no `automation_id` are omitted unless they
/// are leaf nodes with a non-empty `control_type`; their children are still
/// visited at the current depth.
pub fn compact_tree(root: &UiNode) -> Vec<CompactUiNode> {
    let mut nodes = Vec::new();
    let mut key_counts: HashMap<String, usize> = HashMap::new();
    walk_compact(root, "0", 0, &mut key_counts, &mut nodes);
    nodes
}

fn walk_compact(
    node: &UiNode,
    path: &str,
    depth: usize,
    key_counts: &mut HashMap<String, usize>,
    out: &mut Vec<CompactUiNode>,
) {
    let has_name = !node.name.trim().is_empty();
    let has_auto_id = !node.automation_id.trim().is_empty();
    let has_type = !node.control_type.trim().is_empty();
    let is_leaf = node.children.is_empty();

    let keep = has_name || has_auto_id || (is_leaf && has_type);
    if keep {
        let base_key = node_base_key(node, path);
        let occurrence = key_counts
            .entry(base_key.clone())
            .and_modify(|count| *count += 1)
            .or_insert(0);
        let key = if *occurrence == 0 {
            base_key
        } else {
            format!("{base_key}:{occurrence}")
        };
        let id = format!("e{}", out.len() + 1);
        out.push(CompactUiNode {
            id,
            key,
            control_type: node.control_type.clone(),
            name: node.name.clone(),
            automation_id: node.automation_id.clone(),
            bounds: node.bounds.clone(),
            depth,
        });
    }

    let next_depth = if keep { depth + 1 } else { depth };
    for (index, child) in node.children.iter().enumerate() {
        let child_path = format!("{path}/{index}");
        walk_compact(child, &child_path, next_depth, key_counts, out);
    }
}

fn node_base_key(node: &UiNode, path: &str) -> String {
    let control_type = if node.control_type.trim().is_empty() {
        "Control"
    } else {
        node.control_type.trim()
    };
    let auto_id = node.automation_id.trim();
    if !auto_id.is_empty() {
        return format!("{control_type}#id={auto_id}");
    }
    let name = node.name.trim();
    if !name.is_empty() {
        return format!("{control_type}#name={name}");
    }
    format!("{control_type}#path={path}")
}

/// Render a compact UI tree for model prompts, including bounding rectangles.
pub fn format_compact_tree(nodes: &[CompactUiNode], max_nodes: usize) -> String {
    if nodes.is_empty() {
        return String::new();
    }
    let mut lines = Vec::with_capacity(nodes.len().min(max_nodes) + 1);
    for node in nodes.iter().take(max_nodes) {
        let indent = "  ".repeat(node.depth);
        let control_type = if node.control_type.is_empty() {
            "Control"
        } else {
            &node.control_type
        };
        let mut line = format!("{indent}{} {control_type}", node.id);
        if !node.name.is_empty() {
            line.push_str(&format!(" \"{}\"", node.name));
        }
        if !node.automation_id.is_empty() {
            line.push_str(&format!(" #{}", node.automation_id));
        }
        if let Some(bounds) = &node.bounds {
            line.push_str(&format!(
                " [{},{},{},{}]",
                bounds.x, bounds.y, bounds.width, bounds.height
            ));
        }
        lines.push(line);
    }
    if nodes.len() > max_nodes {
        lines.push(format!(
            "... ({} more nodes truncated)",
            nodes.len() - max_nodes
        ));
    }
    lines.join("\n")
}

/// Compute added, removed, and changed nodes between two compacted snapshots.
///
/// Nodes are matched by [`CompactUiNode::key`], so shifting sequential `eN`
/// IDs or wrapper depths due to unrelated siblings does not cause false edits.
pub fn diff_trees(before: &[CompactUiNode], after: &[CompactUiNode]) -> UiDiff {
    let before_map: HashMap<&str, &CompactUiNode> =
        before.iter().map(|n| (n.key.as_str(), n)).collect();
    let after_map: HashMap<&str, &CompactUiNode> =
        after.iter().map(|n| (n.key.as_str(), n)).collect();

    let mut added = Vec::new();
    let mut changed = Vec::new();
    for node in after {
        match before_map.get(node.key.as_str()) {
            None => added.push(node.clone()),
            Some(prev) => {
                if prev.name != node.name
                    || prev.control_type != node.control_type
                    || prev.automation_id != node.automation_id
                    || prev.bounds != node.bounds
                {
                    changed.push(UiNodeChange {
                        before: (*prev).clone(),
                        after: node.clone(),
                    });
                }
            }
        }
    }

    let mut removed = Vec::new();
    for node in before {
        if !after_map.contains_key(node.key.as_str()) {
            removed.push(node.clone());
        }
    }

    UiDiff {
        added,
        removed,
        changed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(
        name: &str,
        control_type: &str,
        automation_id: &str,
        bounds: Option<UiBounds>,
        children: Vec<UiNode>,
    ) -> UiNode {
        UiNode {
            name: name.into(),
            control_type: control_type.into(),
            automation_id: automation_id.into(),
            bounds,
            children,
        }
    }

    fn bounds(x: i32, y: i32, width: i32, height: i32) -> Option<UiBounds> {
        Some(UiBounds {
            x,
            y,
            width,
            height,
        })
    }

    #[test]
    fn empty_tree_compacts_and_formats_empty() {
        let root = node("", "", "", None, vec![]);
        let compact = compact_tree(&root);
        assert!(compact.is_empty());
        assert_eq!(format_compact_tree(&compact, 20), "");
    }

    #[test]
    fn skips_unnamed_wrappers_and_keeps_controls_and_bounds() {
        let tree = node(
            "Notepad",
            "Window",
            "mainWin",
            bounds(0, 0, 800, 600),
            vec![node(
                "",
                "Pane",
                "",
                None,
                vec![
                    node("Save", "Button", "btnSave", bounds(10, 20, 80, 30), vec![]),
                    node("", "Separator", "", None, vec![]),
                ],
            )],
        );

        let compact = compact_tree(&tree);
        assert_eq!(compact.len(), 3);
        assert_eq!(compact[0].id, "e1");
        assert_eq!(compact[0].depth, 0);
        assert_eq!(compact[1].id, "e2");
        assert_eq!(compact[1].depth, 1);
        assert_eq!(compact[1].bounds, bounds(10, 20, 80, 30));
        // Leaf control with a control_type is preserved even without name/id.
        assert_eq!(compact[2].id, "e3");
        assert_eq!(compact[2].control_type, "Separator");
        assert_eq!(compact[2].depth, 1);
    }

    #[test]
    fn formats_compact_tree_with_bounds_and_truncation() {
        let tree = node(
            "App",
            "Window",
            "app",
            bounds(0, 0, 1000, 700),
            vec![
                node("OK", "Button", "ok", bounds(10, 20, 60, 25), vec![]),
                node("Cancel", "Button", "cancel", None, vec![]),
            ],
        );

        let compact = compact_tree(&tree);
        let full = format_compact_tree(&compact, 10);
        assert_eq!(
            full,
            "e1 Window \"App\" #app [0,0,1000,700]\n  e2 Button \"OK\" #ok [10,20,60,25]\n  e3 Button \"Cancel\" #cancel"
        );

        let truncated = format_compact_tree(&compact, 2);
        assert!(truncated.ends_with("... (1 more nodes truncated)"));
    }

    #[test]
    fn disambiguates_duplicate_keys_deterministically() {
        let tree = node(
            "Root",
            "Window",
            "",
            None,
            vec![
                node("Item", "ListItem", "", None, vec![]),
                node("Item", "ListItem", "", None, vec![]),
            ],
        );

        let first = compact_tree(&tree);
        let second = compact_tree(&tree);
        assert_eq!(first, second);
        assert_ne!(first[1].key, first[2].key);
        assert_eq!(first[1].id, "e2");
        assert_eq!(first[2].id, "e3");
    }

    #[test]
    fn diff_detects_added_removed_and_changed_nodes() {
        let before_tree = node(
            "Main",
            "Window",
            "win",
            bounds(0, 0, 800, 600),
            vec![
                node("Save", "Button", "save", bounds(10, 10, 80, 30), vec![]),
                node("Old", "Button", "old", bounds(10, 50, 80, 30), vec![]),
            ],
        );
        let after_tree = node(
            "Main",
            "Window",
            "win",
            bounds(0, 0, 800, 600),
            vec![
                node("Banner", "Text", "banner", bounds(0, 0, 800, 24), vec![]),
                node(
                    "Save All",
                    "Button",
                    "save",
                    bounds(10, 40, 100, 30),
                    vec![],
                ),
            ],
        );

        let before = compact_tree(&before_tree);
        let after = compact_tree(&after_tree);
        assert!(diff_trees(&before, &before).is_empty());

        let diff = diff_trees(&before, &after);
        assert_eq!(diff.added.len(), 1);
        assert_eq!(diff.added[0].automation_id, "banner");
        assert_eq!(diff.removed.len(), 1);
        assert_eq!(diff.removed[0].automation_id, "old");
        assert_eq!(diff.changed.len(), 1);
        assert_eq!(diff.changed[0].before.name, "Save");
        assert_eq!(diff.changed[0].after.name, "Save All");
        assert_eq!(diff.changed[0].after.bounds, bounds(10, 40, 100, 30));
    }

    #[test]
    fn inserting_sibling_does_not_mark_unchanged_control_as_changed() {
        let before_tree = node(
            "Main",
            "Window",
            "win",
            bounds(0, 0, 800, 600),
            vec![node(
                "Submit",
                "Button",
                "submit",
                bounds(10, 10, 80, 30),
                vec![],
            )],
        );
        let after_tree = node(
            "Main",
            "Window",
            "win",
            bounds(0, 0, 800, 600),
            vec![
                node("Notice", "Text", "notice", None, vec![]),
                node("Submit", "Button", "submit", bounds(10, 10, 80, 30), vec![]),
            ],
        );

        let diff = diff_trees(&compact_tree(&before_tree), &compact_tree(&after_tree));
        assert_eq!(diff.added.len(), 1);
        assert!(diff.removed.is_empty());
        assert!(diff.changed.is_empty());
    }
}
