//! The GitHub commands: pull requests, issues, milestones, labels and the task picker.

use std::collections::HashMap;

use tauri::State;

use poimen_core::gh_aw_runs::CloudRuns;
use poimen_core::github;
use poimen_core::label_icons::{self, IconUse, LabelIcon};
use poimen_core::leading_labels::{self, LeadingLabel};

use crate::github_issues_mirror::PinaxMirrors;
use crate::{
    AzureClient, GithubClient, azure_pull_list, azure_pulls, azure_work_items, github_aw_runs,
    github_branches, github_issues, github_milestones, github_pulls, home_dir,
};

/// The pinax mirror of the issues, or none when `github.issueMirror` is off (read on each call).
fn issue_mirrors() -> Option<&'static dyn github_issues::Mirrors> {
    let on = home_dir().is_none_or(|h| crate::settings::load(&h).github_issue_mirror);
    on.then_some(&PinaxMirrors as &'static dyn github_issues::Mirrors)
}

/// Open pull requests of the GitHub repositories among `dirs` (space and explorer directories),
/// one GraphQL query per repository. A failing repository carries its own error. Read-only.
#[tauri::command]
pub(crate) async fn github_pulls(
    client: State<'_, GithubClient>,
    dirs: Vec<String>,
) -> Result<github_pulls::Pulls, String> {
    let client = client.inner().clone();
    let home = home_dir();
    let dirs: Vec<String> = dirs
        .iter()
        .map(|d| github_pulls::expand_home(d, home.as_deref()))
        .collect();
    tauri::async_runtime::spawn_blocking(move || github_pulls::load(&client, &dirs))
        .await
        .map_err(|e| e.to_string())
}

/// Active pull requests of the Azure DevOps repositories among `dirs` (#1718), read through `az`.
/// A failing repository carries its own error. Read-only.
#[tauri::command]
pub(crate) async fn azure_pulls(
    client: State<'_, AzureClient>,
    dirs: Vec<String>,
) -> Result<azure_pull_list::Pulls, String> {
    let client = client.inner().clone();
    let home = home_dir();
    let dirs: Vec<String> = dirs
        .iter()
        .map(|d| github_pulls::expand_home(d, home.as_deref()))
        .collect();
    tauri::async_runtime::spawn_blocking(move || azure_pull_list::load(&client, &dirs))
        .await
        .map_err(|e| e.to_string())
}

/// Open work items of the current iteration of the Azure DevOps projects among `dirs` (#1848),
/// read through `az`. A failing project carries its own error. Read-only.
#[tauri::command]
pub(crate) async fn azure_work_items(
    client: State<'_, AzureClient>,
    dirs: Vec<String>,
) -> Result<azure_work_items::WorkItems, String> {
    let client = client.inner().clone();
    let home = home_dir();
    let dirs: Vec<String> = dirs
        .iter()
        .map(|d| github_pulls::expand_home(d, home.as_deref()))
        .collect();
    tauri::async_runtime::spawn_blocking(move || azure_work_items::load(&client, &dirs))
        .await
        .map_err(|e| e.to_string())
}

/// One pull request in detail (body, checks, reviews, linked issues) in the repository of `root`.
/// Read-only; the GraphQL cache of the client holds it for 30 s.
#[tauri::command]
pub(crate) async fn github_pull_detail(
    client: State<'_, GithubClient>,
    root: String,
    number: u64,
) -> Result<github_pulls::PullDetail, github::GhError> {
    let client = client.inner().clone();
    let root = github_pulls::expand_home(&root, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || github_pulls::load_detail(&client, &root, number))
        .await
        .map_err(|e| github::GhError::Other {
            message: e.to_string(),
        })?
}

/// A write on a pull request (review, ready/draft, close/reopen). Runs only on explicit user
/// input; the client drops the caches of the repository afterwards.
#[tauri::command]
pub(crate) async fn github_pr_action(
    client: State<'_, GithubClient>,
    root: String,
    number: u64,
    action: github_pulls::PrAction,
    body: Option<String>,
) -> Result<(), github::GhError> {
    let client = client.inner().clone();
    let root = github_pulls::expand_home(&root, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        github_pulls::run_action(&client, &root, number, action, body.as_deref())
    })
    .await
    .map_err(|e| github::GhError::Other {
        message: e.to_string(),
    })?
}

/// Merges a pull request (explicit user input only); refused unless the repository allows the
/// method and the merge state is clean.
#[tauri::command]
pub(crate) async fn github_pr_merge(
    client: State<'_, GithubClient>,
    root: String,
    number: u64,
    method: github_pulls::MergeMethod,
    delete_branch: bool,
) -> Result<(), github::GhError> {
    let client = client.inner().clone();
    let root = github_pulls::expand_home(&root, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        github_pulls::run_merge(&client, &root, number, method, delete_branch)
    })
    .await
    .map_err(|e| github::GhError::Other {
        message: e.to_string(),
    })?
}

/// Turns on auto-merge of a pull request (explicit user input only): GitHub merges it once the
/// requirements are met.
#[tauri::command]
pub(crate) async fn github_pr_auto_merge(
    client: State<'_, GithubClient>,
    root: String,
    number: u64,
    method: github_pulls::MergeMethod,
    delete_branch: bool,
) -> Result<(), github::GhError> {
    let client = client.inner().clone();
    let root = github_pulls::expand_home(&root, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        github_pulls::run_auto_merge(&client, &root, number, method, delete_branch)
    })
    .await
    .map_err(|e| github::GhError::Other {
        message: e.to_string(),
    })?
}

/// Cancels the auto-merge of a pull request.
#[tauri::command]
pub(crate) async fn github_pr_disable_auto_merge(
    client: State<'_, GithubClient>,
    root: String,
    number: u64,
) -> Result<(), github::GhError> {
    let client = client.inner().clone();
    let root = github_pulls::expand_home(&root, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        github_pulls::run_disable_auto_merge(&client, &root, number)
    })
    .await
    .map_err(|e| github::GhError::Other {
        message: e.to_string(),
    })?
}

/// Re-runs the failed jobs of the failed runs of the head commit; answers the number of runs.
#[tauri::command]
pub(crate) async fn github_pr_rerun(
    client: State<'_, GithubClient>,
    root: String,
    number: u64,
) -> Result<usize, github::GhError> {
    let client = client.inner().clone();
    let root = github_pulls::expand_home(&root, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || github_pulls::run_rerun(&client, &root, number))
        .await
        .map_err(|e| github::GhError::Other {
            message: e.to_string(),
        })?
}

/// Writes the failed check logs of pull request `number` into `worktree`
/// (`.agents/state/ci-failed-<nr>.log`) and answers the file's path.
#[tauri::command]
pub(crate) async fn github_pr_ci_log(
    client: State<'_, GithubClient>,
    root: String,
    number: u64,
    worktree: String,
) -> Result<String, github::GhError> {
    let client = client.inner().clone();
    let root = github_pulls::expand_home(&root, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        github_pulls::run_ci_log(&client, &root, number, &worktree, home_dir().as_deref())
    })
    .await
    .map_err(|e| github::GhError::Other {
        message: e.to_string(),
    })?
}

/// The gh-aw runs on GitHub Actions of the repositories among `dirs` (ADR 0038). Read-only.
#[tauri::command]
pub(crate) async fn github_aw_runs(
    client: State<'_, GithubClient>,
    details: State<'_, crate::AwDetails>,
    dirs: Vec<String>,
) -> Result<CloudRuns, String> {
    let client = client.inner().clone();
    let details = details.inner().clone();
    let home = home_dir();
    let dirs: Vec<String> = dirs
        .iter()
        .map(|d| github_pulls::expand_home(d, home.as_deref()))
        .collect();
    tauri::async_runtime::spawn_blocking(move || github_aw_runs::load(&client, &details, &dirs))
        .await
        .map_err(|e| e.to_string())
}

/// The label names of the repository of `root`. Read-only.
#[tauri::command]
pub(crate) async fn github_labels(
    client: State<'_, GithubClient>,
    root: String,
) -> Result<Vec<String>, github::GhError> {
    let client = client.inner().clone();
    let root = github_pulls::expand_home(&root, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || github_pulls::repo_labels(&client, &root))
        .await
        .map_err(|e| github::GhError::Other {
            message: e.to_string(),
        })?
}

/// The pull request (open or merged) of the branch of each directory, one GraphQL query per
/// GitHub repository and one `az repos pr list` per Azure DevOps branch (#1001); directories
/// without one are left out. Read-only; `gh` and `az` errors give an empty answer.
#[tauri::command]
pub(crate) async fn branch_pulls(
    client: State<'_, GithubClient>,
    az: State<'_, crate::AzureClient>,
    dirs: Vec<String>,
) -> Result<HashMap<String, github_branches::BranchPull>, String> {
    let client = client.inner().clone();
    let az = az.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut found = crate::azure_pulls::load(&az, dirs.clone());
        let github: Vec<String> = dirs
            .into_iter()
            .filter(|d| !found.contains_key(d))
            .collect();
        found.extend(github_branches::load(&client, github));
        found
    })
    .await
    .map_err(|e| e.to_string())
}

/// One issue in detail (body, labels, sub-issues, closing pull requests) in the repository of
/// `root`. Read-only; the GraphQL cache of the client holds it for 30 s.
#[tauri::command]
pub(crate) async fn github_issue_detail(
    client: State<'_, GithubClient>,
    root: String,
    number: u64,
) -> Result<github_issues::IssueDetail, github::GhError> {
    let client = client.inner().clone();
    let root = github_pulls::expand_home(&root, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || github_issues::load_detail(&client, &root, number))
        .await
        .map_err(|e| github::GhError::Other {
            message: e.to_string(),
        })?
}

/// Edits an issue (title, body, labels, assignees, milestone). A new body is written only when
/// GitHub still holds the body the pane loaded, unless the user chose to overwrite.
#[tauri::command]
pub(crate) async fn github_issue_edit(
    client: State<'_, GithubClient>,
    root: String,
    number: u64,
    edit: github_issues::IssueEdit,
) -> Result<github_issues::EditOutcome, github::GhError> {
    let client = client.inner().clone();
    let root = github_pulls::expand_home(&root, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        github_issues::run_edit(&client, issue_mirrors(), &root, number, &edit)
    })
    .await
    .map_err(|e| github::GhError::Other {
        message: e.to_string(),
    })?
}

/// Creates an issue, as a sub-issue of `parent` when given. Explicit user input only.
#[tauri::command]
pub(crate) async fn github_issue_create(
    client: State<'_, GithubClient>,
    root: String,
    issue: github_issues::NewIssue,
) -> Result<github_issues::CreatedIssue, github::GhError> {
    let client = client.inner().clone();
    let root = github_pulls::expand_home(&root, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        github_issues::run_create(&client, issue_mirrors(), &root, &issue)
    })
    .await
    .map_err(|e| github::GhError::Other {
        message: e.to_string(),
    })?
}

/// Moves an issue under another parent (removed from the old one first).
#[tauri::command]
pub(crate) async fn github_issue_change_parent(
    client: State<'_, GithubClient>,
    root: String,
    number: u64,
    old_parent: Option<u64>,
    new_parent: u64,
) -> Result<(), github::GhError> {
    let client = client.inner().clone();
    let root = github_pulls::expand_home(&root, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        github_issues::run_change_parent(
            &client,
            issue_mirrors(),
            &root,
            number,
            old_parent,
            new_parent,
        )
    })
    .await
    .map_err(|e| github::GhError::Other {
        message: e.to_string(),
    })?
}

/// Closes an issue (completed or not planned) or reopens it. Explicit user input only.
#[tauri::command]
pub(crate) async fn github_issue_action(
    client: State<'_, GithubClient>,
    root: String,
    number: u64,
    action: github_issues::IssueAction,
) -> Result<(), github::GhError> {
    let client = client.inner().clone();
    let root = github_pulls::expand_home(&root, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        github_issues::run_action(&client, issue_mirrors(), &root, number, action)
    })
    .await
    .map_err(|e| github::GhError::Other {
        message: e.to_string(),
    })?
}

/// Issues of the GitHub repositories among `dirs` with parent links and linked pull requests (open
/// ones, or the closed ones with `closed`), up to 300 per repository, from the local pinax mirror
/// (`force` refreshes it although its last refresh is recent), else from GraphQL.
#[tauri::command]
pub(crate) async fn github_issues(
    client: State<'_, GithubClient>,
    dirs: Vec<String>,
    closed: Option<bool>,
    force: Option<bool>,
) -> Result<Vec<github_issues::RepoIssues>, String> {
    let client = client.inner().clone();
    let home = home_dir();
    let dirs: Vec<String> = dirs
        .iter()
        .map(|d| github_pulls::expand_home(d, home.as_deref()))
        .collect();
    let closed = closed.unwrap_or(false);
    let force = force.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        github_issues::load(&client, issue_mirrors(), &dirs, closed, force)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Open milestones of the GitHub repositories among `dirs` (REST with ETag), ordered by version
/// with the current one marked. Read-only.
#[tauri::command]
pub(crate) async fn github_milestones(
    client: State<'_, GithubClient>,
    dirs: Vec<String>,
) -> Result<Vec<github_milestones::RepoMilestones>, String> {
    let client = client.inner().clone();
    let home = home_dir();
    let dirs: Vec<String> = dirs
        .iter()
        .map(|d| github_pulls::expand_home(d, home.as_deref()))
        .collect();
    tauri::async_runtime::spawn_blocking(move || github_milestones::load(&client, &dirs))
        .await
        .map_err(|e| e.to_string())
}

/// A write on a milestone (create, edit, close). Runs only on explicit user input; the client
/// drops the caches of the repository afterwards.
#[tauri::command]
pub(crate) async fn github_milestone_write(
    client: State<'_, GithubClient>,
    root: String,
    write: github_milestones::MilestoneWrite,
) -> Result<(), github::GhError> {
    let client = client.inner().clone();
    let root = github_pulls::expand_home(&root, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        github_milestones::run_write(&client, &root, &write)
    })
    .await
    .map_err(|e| github::GhError::Other {
        message: e.to_string(),
    })?
}

/// The suggested title (`M<n+1>`) of a new milestone of the repository of `root`. Read-only.
#[tauri::command]
pub(crate) async fn github_milestone_title(
    client: State<'_, GithubClient>,
    root: String,
) -> Result<String, github::GhError> {
    let client = client.inner().clone();
    let root = github_pulls::expand_home(&root, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || github_milestones::suggest_title(&client, &root))
        .await
        .map_err(|e| github::GhError::Other {
            message: e.to_string(),
        })?
}

/// `owner/name` of the GitHub `origin` of `dir`, `None` for a directory without one (read-only).
#[tauri::command]
pub(crate) async fn github_repo(dir: String) -> Option<github::Repo> {
    let dir = github_pulls::expand_home(&dir, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || github::repo_of(std::path::Path::new(&dir)))
        .await
        .ok()
        .flatten()
}

/// The Azure DevOps repository of the `origin` of `dir`, `None` for any other directory; reads the
/// git configuration only, never starts `az`.
#[tauri::command]
pub(crate) async fn azure_repo(dir: String) -> Option<azure_pulls::AzureRepo> {
    let dir = github_pulls::expand_home(&dir, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || azure_pulls::repo_of(std::path::Path::new(&dir)))
        .await
        .ok()
        .flatten()
}

/// The leading labels of the repository of `dir` (`github.leadingLabels`): its project file's
/// list, else the user's, else the defaults. Read-only.
#[tauri::command]
pub(crate) async fn github_leading_labels(dir: String) -> Vec<LeadingLabel> {
    let dir = github_pulls::expand_home(&dir, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || leading_labels_of(&dir))
        .await
        .unwrap_or_else(|_| leading_labels::defaults())
}

fn leading_labels_of(dir: &str) -> Vec<LeadingLabel> {
    leading_labels::for_root(&root_of(dir), home_dir().as_deref())
}

fn root_of(dir: &str) -> String {
    poimen_core::git::toplevel(dir).unwrap_or_else(|| dir.to_owned())
}

/// The `github.labelIcons` of the repository of `dir`: the user's with the project file's.
/// Read-only.
#[tauri::command]
pub(crate) async fn github_label_icons(dir: String) -> Vec<LabelIcon> {
    let dir = github_pulls::expand_home(&dir, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        label_icons::for_root(&root_of(&dir), home_dir().as_deref())
    })
    .await
    .unwrap_or_default()
}

/// Every icon name of `config.json` and of the project files of the repositories of `dirs`, for the
/// settings view to report the unknown ones. Read-only.
#[tauri::command]
pub(crate) async fn github_configured_icons(dirs: Vec<String>) -> Vec<IconUse> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = home_dir();
        let roots: Vec<String> = dirs
            .iter()
            .map(|d| root_of(&github_pulls::expand_home(d, home.as_deref())))
            .collect();
        label_icons::configured(&roots, home.as_deref())
    })
    .await
    .unwrap_or_default()
}

/// Open issues of the GitHub repository of `dir` for the task picker (REST with ETag cache, pull
/// requests filtered out, up to 300). Read-only.
#[tauri::command]
pub(crate) async fn task_issues(
    client: State<'_, GithubClient>,
    dir: String,
) -> Result<Vec<github::OpenIssue>, github::GhError> {
    let client = client.inner().clone();
    let dir = github_pulls::expand_home(&dir, home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        let repo = github::repo_of(std::path::Path::new(&dir)).ok_or(github::GhError::Other {
            message: "no GitHub repository".into(),
        })?;
        github::open_issues(&client, &repo, &leading_labels_of(&dir))
    })
    .await
    .unwrap_or_else(|e| {
        Err(github::GhError::Other {
            message: e.to_string(),
        })
    })
}
