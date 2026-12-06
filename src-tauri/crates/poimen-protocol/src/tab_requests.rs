//! Params of the `tab.*` requests.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::WorkerWorktree;

/// `tab.create`: a new tab at the end of the space, with `terminal_id` (moved out of its tab) or
/// a new terminal (the space's cwd, the default shell).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabCreate {
    pub space_id: String,
    /// Defaults to the name of the terminal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_id: Option<String>,
    /// Extra environment, added after the server's own variables (`POIMEN_SOCKET`, `POIMEN_TERMINAL_ID` stay).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabRename {
    pub tab_id: String,
    pub name: String,
}

/// `tab.close`: closes the tab and its terminals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabClose {
    pub tab_id: String,
}

/// `tab.move`: moves the tab to `index` of its space's order (past the end: the last place).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabMove {
    pub tab_id: String,
    pub index: usize,
}

/// How a split arranges its two children: `right` puts the second one right of the first,
/// `down` below it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitDirection {
    #[default]
    Right,
    Down,
}

/// `tab.split`: creates a terminal and splits the leaf of `terminal_id` into the old leaf (first
/// child) and the new terminal (second child).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TabSplit {
    pub terminal_id: String,
    pub direction: SplitDirection,
    /// The share of the old leaf; [`DEFAULT_SPLIT_RATIO`] when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<f64>,
    /// Defaults to the cwd of the split terminal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Program and arguments, never through a shell; defaults to the user's `$SHELL`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<Vec<String>>,
    /// Extra environment, added after the server's own variables (`POIMEN_SOCKET`, `POIMEN_TERMINAL_ID` stay).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Becomes `Terminal.started_by` of the new terminal (#1549), like `TerminalCreate.started_by`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_by: Option<String>,
    /// The task worktree the new terminal works in, like `TerminalCreate.worker_worktree`: the
    /// server cleans it up after its workers (#1556, ADR 0027).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_worktree: Option<WorkerWorktree>,
}

/// `tab.resize_split`: sets the ratio of one split; an unknown `split_id` is `not_found`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabResizeSplit {
    pub tab_id: String,
    pub split_id: String,
    pub ratio: f64,
}

/// `tab.focus`: makes the tab the space's active tab and, with `terminal_id`, that leaf the
/// tab's active terminal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabFocus {
    pub tab_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_id: Option<String>,
}
