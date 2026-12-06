//! Merging a pull request (`github_pr_merge`, `github_pr_auto_merge`, `github_pr_disable_auto_merge`).

use crate::github::{Client, GhError, Repo, Runner, repo_of};
use crate::github_pulls::load_detail;

/// How to merge (`github_pr_merge`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeMethod {
    Squash,
    Merge,
    Rebase,
}

impl MergeMethod {
    fn name(self) -> &'static str {
        match self {
            Self::Squash => "squash",
            Self::Merge => "merge",
            Self::Rebase => "rebase",
        }
    }
}

/// `gh pr merge` argv; argv only. `auto` adds `--auto` (GitHub merges once the requirements are
/// met).
pub fn merge_argv(
    repo: &Repo,
    number: u64,
    method: MergeMethod,
    delete_branch: bool,
    auto: bool,
) -> Vec<String> {
    let mut argv: Vec<String> = vec![
        "pr".into(),
        "merge".into(),
        number.to_string(),
        format!("--{}", method.name()),
    ];
    if auto {
        argv.push("--auto".into());
    }
    if delete_branch {
        argv.push("--delete-branch".into());
    }
    argv.extend(["-R".into(), format!("{}/{}", repo.owner, repo.name)]);
    argv
}

/// `gh pr merge --disable-auto` argv: cancels a pending auto-merge.
pub fn disable_auto_argv(repo: &Repo, number: u64) -> Vec<String> {
    vec![
        "pr".into(),
        "merge".into(),
        number.to_string(),
        "--disable-auto".into(),
        "-R".into(),
        format!("{}/{}", repo.owner, repo.name),
    ]
}

/// Merges pull request `number` after checking against a fresh read that the repository allows
/// `method` and the merge state permits it.
pub fn run_merge<R: Runner>(
    client: &Client<R>,
    root: &str,
    number: u64,
    method: MergeMethod,
    delete_branch: bool,
) -> Result<(), GhError> {
    let repo = repo_of(std::path::Path::new(root)).ok_or(GhError::NotFound)?;
    let detail = load_detail(client, root, number)?;
    let refuse = |message: String| Err(GhError::Other { message });
    if let Some(reason) = &detail.merge_block {
        return refuse(reason.clone());
    }
    if !detail.merge_methods.iter().any(|m| m == method.name()) {
        return refuse(format!(
            "The repository does not allow {} merges.",
            method.name()
        ));
    }
    client
        .mutate(
            &repo,
            &merge_argv(&repo, number, method, delete_branch, false),
        )
        .map(|_| ())
}

/// Turns on auto-merge of pull request `number` after checking against a fresh read that the
/// repository allows it and `method`, and that the pull request is open, not a draft and has no
/// auto-merge yet. Unlike [`run_merge`] it does not need a clean merge state.
pub fn run_auto_merge<R: Runner>(
    client: &Client<R>,
    root: &str,
    number: u64,
    method: MergeMethod,
    delete_branch: bool,
) -> Result<(), GhError> {
    let repo = repo_of(std::path::Path::new(root)).ok_or(GhError::NotFound)?;
    let detail = load_detail(client, root, number)?;
    let refuse = |message: &str| {
        Err(GhError::Other {
            message: message.to_owned(),
        })
    };
    if detail.state != "OPEN" {
        return refuse("The pull request is not open.");
    }
    if detail.is_draft {
        return refuse("The pull request is a draft.");
    }
    if !detail.auto_merge_allowed {
        return refuse("The repository does not allow auto-merge.");
    }
    if detail.auto_merge.is_some() {
        return refuse("Auto-merge is already on.");
    }
    if !detail.merge_methods.iter().any(|m| m == method.name()) {
        return refuse(&format!(
            "The repository does not allow {} merges.",
            method.name()
        ));
    }
    client
        .mutate(
            &repo,
            &merge_argv(&repo, number, method, delete_branch, true),
        )
        .map(|_| ())
}

/// Cancels the auto-merge of pull request `number`.
pub fn run_disable_auto_merge<R: Runner>(
    client: &Client<R>,
    root: &str,
    number: u64,
) -> Result<(), GhError> {
    let repo = repo_of(std::path::Path::new(root)).ok_or(GhError::NotFound)?;
    client
        .mutate(&repo, &disable_auto_argv(&repo, number))
        .map(|_| ())
}
