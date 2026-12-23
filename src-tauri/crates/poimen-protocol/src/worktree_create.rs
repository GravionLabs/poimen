//! `worktree.create`.

use serde::{Deserialize, Serialize};

/// The issue of `worktree.create`; its fields fill the task mode's templates.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskIssue {
    pub nr: u64,
    pub title: String,
    #[serde(default)]
    pub url: String,
}

/// Params of `worktree.create` (#282): the worktree of `issue` for task mode `mode` of the
/// repository of `repo_dir`, as `task_worktree` of the app.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeCreate {
    pub repo_dir: String,
    pub issue: TaskIssue,
    pub mode: String,
    /// A worktree of this branch instead of the issue's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// A worktree detached at this commit or ref instead; its answer has an empty `branch`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_ref: Option<String>,
}

/// Result of `worktree.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeCreateResult {
    pub path: String,
    pub branch: String,
    /// `false` when an existing worktree of the branch was returned.
    pub created: bool,
}
