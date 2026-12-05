//! The commands that make a worktree for new work: for an issue, a branch name and a pull request.

use crate::{get_settings, git, tasks, trust, worktree};
use poimen_core::{multi_task, repos};

/// The task modes of the repository of `repo_dir` (the user's, with a trusted project file's).
fn task_modes(repo_dir: &str) -> tasks::Resolved {
    let settings = get_settings();
    let root = git::toplevel(repo_dir).unwrap_or_else(|| repo_dir.to_owned());
    let sources = trust::Sources::read(&root);
    tasks::for_project(&settings.tasks, &sources, &settings.trusted_projects)
}

/// Creates or reuses the git worktree and branch of `issue` for the task mode `mode` of the
/// repository of `repo_dir` (see `worktree::ensure`).
#[tauri::command]
pub async fn task_worktree(
    repo_dir: String,
    issue: worktree::Issue,
    mode: String,
) -> Result<worktree::Worktree, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let resolved = task_modes(&repo_dir);
        let found = resolved
            .modes
            .modes
            .iter()
            .find(|m| m.name == mode)
            .ok_or_else(|| format!("unknown task mode {mode:?}"))?;
        worktree::ensure(
            &repo_dir,
            &issue,
            &found.branch,
            &resolved.modes.worktree_dir,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Creates or reuses the worktree of the branch `branch`, new from `base` (see
/// `poimen_core::branch_worktree::for_branch`); the place follows `tasks.worktreeDir`.
#[tauri::command]
pub async fn branch_worktree(
    repo_dir: String,
    branch: String,
    base: Option<String>,
) -> Result<worktree::Worktree, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = task_modes(&repo_dir).modes.worktree_dir;
        poimen_core::branch_worktree::for_branch(&repo_dir, &branch, base.as_deref(), &dir)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Creates or reuses a worktree with the head of pull request `nr` checked out (see
/// `worktree::pr_worktree`); the place follows `tasks.worktreeDir`.
#[tauri::command]
pub async fn pr_worktree(
    repo_dir: String,
    nr: u64,
    head_ref: Option<String>,
) -> Result<worktree::Worktree, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = task_modes(&repo_dir).modes.worktree_dir;
        worktree::pr_worktree(&repo_dir, nr, head_ref.as_deref(), &dir)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The worktrees of the repository of `dir` with their branches.
#[tauri::command]
pub async fn worktree_branches(dir: String) -> Result<Vec<worktree::Checkout>, String> {
    tauri::async_runtime::spawn_blocking(move || worktree::list_worktrees(&dir))
        .await
        .map_err(|e| e.to_string())?
}

/// Creates the multi-repo task `name` (ADR 0029, `poimen_core::multi_task::create`): the task
/// folder under `tasksDir` with one worktree per repository of `repos` on `branch`, each from its
/// base, the trusted setups and the task record. Every clone is located or cloned
/// (`repos::ensure`) before anything is created; a failure names the repository.
#[tauri::command]
pub async fn multi_task_worktrees(
    name: String,
    branch: String,
    repos: Vec<multi_task::RepoSpec>,
) -> Result<multi_task::Created, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = crate::home_dir();
        let template = repos::user_repos_dir(home.as_deref());
        let tasks_dir = multi_task::user_tasks_dir(home.as_deref())?;
        let mut clones = Vec::with_capacity(repos.len());
        for spec in repos {
            let clone = repos::ensure(
                &repos::SystemGh,
                home.as_deref(),
                &template,
                &spec.owner,
                &spec.repo,
            )
            .map_err(|e| format!("{}: {e}", spec.full_name()))?;
            clones.push((spec, std::path::PathBuf::from(clone.path)));
        }
        let trusted = get_settings().trusted_projects;
        multi_task::create(
            &tasks_dir,
            &name,
            &branch,
            &clones,
            &trusted,
            &poimen_core::project_runner::SystemRunner,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
