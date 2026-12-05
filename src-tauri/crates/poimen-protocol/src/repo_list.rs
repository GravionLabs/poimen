//! Params and results of `repo.ensure` (#282), `repo.list` and `repo.clone` (#1717, ADR 0030 "Repository list and
//! clone"): the repositories of a source root and the clone of one of them below the root.

use serde::{Deserialize, Serialize};

/// Params of `repo.list`: the repositories of the source root whose path is `path` in the
/// server's user config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoList {
    pub path: String,
}

/// A repository of a source root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoListItem {
    pub name: String,
    /// The directory name below the root: `name` made safe (like a task folder); it differs from
    /// `name` when the name is not a safe directory name, and is shown before the clone.
    pub folder: String,
    /// `true` when a clone of the repository is below the root.
    pub cloned: bool,
    /// The clone's path when `cloned`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloned_path: Option<String>,
    /// Archived (GitHub) or disabled (Azure DevOps); such a repository cannot be cloned here.
    #[serde(default)]
    pub archived: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Result of `repo.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoListResult {
    /// The root as the server read it: `path`, `provider` and the normalized `url`.
    pub path: String,
    pub provider: String,
    pub url: String,
    /// The directory of the root on the server's machine (`~` resolved).
    pub dir: String,
    pub repos: Vec<RepoListItem>,
    /// The provider has more repositories than the list holds.
    #[serde(default)]
    pub truncated: bool,
}

/// Params of `repo.clone`: the repository `name` of the source root at `path`; the target is
/// `<root>/<folder>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoClone {
    pub path: String,
    pub name: String,
}

/// Result of `repo.clone`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoCloneResult {
    /// The clone's path on the server's machine.
    pub path: String,
    /// `true`: cloned now; `false`: the target already was a clone of the repository.
    pub cloned: bool,
}

/// Params of `repo.ensure` (#282): the GitHub repository `owner/repo`, at its path under
/// `reposDir` of the server's user config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoEnsure {
    pub owner: String,
    pub repo: String,
}

/// Result of `repo.ensure`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoEnsureResult {
    /// The repository's path on the server's machine.
    pub path: String,
    /// `true`: cloned now; `false`: an existing clone, fetched.
    pub cloned: bool,
}
