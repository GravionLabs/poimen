//! Params and result of `worktree.cleanup` (#284): "Clean up merged tasks".

use serde::{Deserialize, Serialize};

/// A merged pull request of `worktree.cleanup`: its head branch and number. Several may have the
/// same head branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergedPull {
    pub branch: String,
    pub number: u64,
}

/// Params of `worktree.cleanup` (#284): "Clean up merged tasks" in the clone of `owner/repo`
/// under `reposDir` of the server's user config. `merged` comes from the client's `gh`; only the
/// git work runs on the server's machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeCleanup {
    pub owner: String,
    pub repo: String,
    pub merged: Vec<MergedPull>,
    /// A space of this server that is never touched (the client's focused one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focused_space: Option<String>,
    /// Remove without the project's teardown when the project file is not trusted.
    #[serde(default)]
    pub skip_teardown: bool,
}

/// A worktree `worktree.cleanup` removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanupRemoved {
    pub path: String,
    pub branch: String,
    pub pr: u64,
    pub branch_deleted: bool,
    /// Why the branch was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A worktree `worktree.cleanup` left, with the reason and the command to remove it by hand. A
/// detached worktree has an empty `branch` and `command` and `pr` 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanupLeft {
    pub path: String,
    pub branch: String,
    pub pr: u64,
    pub reason: String,
    pub command: String,
}

/// Result of `worktree.cleanup`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeCleanupResult {
    /// The clone on the server's machine; `None` when there is none (nothing to clean up).
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub removed: Vec<CleanupRemoved>,
    #[serde(default)]
    pub left: Vec<CleanupLeft>,
    /// The project file has a teardown but is not trusted on that machine: nothing was removed.
    #[serde(default)]
    pub teardown_untrusted: bool,
}
