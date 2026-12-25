//! The commands that make a worktree for new work: for an issue, a branch name and a pull request.

use crate::backend::Backend;
use crate::commands::settings::get_settings;
use crate::{git, tasks, trust, worktree};
use poimen_core::{multi_task, repos};

/// The task modes of the repository of `repo_dir` (the user's, with a trusted project file's).
pub(crate) fn task_modes(repo_dir: &str) -> tasks::Resolved {
    let settings = get_settings();
    let root = git::toplevel(repo_dir).unwrap_or_else(|| repo_dir.to_owned());
    let sources = trust::Sources::read(&root);
    tasks::for_project(&settings.tasks, &sources, &settings.trusted_projects)
}

/// Creates or reuses the git worktree and branch of `issue` for the task mode `mode` of the
/// repository of `repo_dir` (see `worktree::ensure`); a new one gets the listed ignored files.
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
        let wt = worktree::ensure(
            &repo_dir,
            &issue,
            &found.branch,
            &resolved.modes.worktree_dir,
        )?;
        // The listed ignored files of a trusted project (#1379), as `worktree.create` does.
        let trusted = get_settings().trusted_projects;
        poimen_core::worktree_copy::after_create(&repo_dir, &wt, &trusted);
        Ok(wt)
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
        let roots = poimen_core::source_roots::user_roots(home.as_deref());
        let tasks_dir = multi_task::user_tasks_dir(home.as_deref())?;
        let mut clones = Vec::with_capacity(repos.len());
        for spec in repos {
            let clone = repos::ensure(
                &repos::SystemGh,
                home.as_deref(),
                &template,
                &roots,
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

/// The merged pull request of a task repository's branch, from the local `gh`.
fn merged_of(r: &multi_task::TaskRepo) -> Result<Option<u64>, String> {
    let repo = crate::github::Repo {
        host: "github.com".into(),
        owner: r.owner.clone(),
        name: r.repo.clone(),
    };
    let merged = worktree::merged_prs(&crate::github::SystemRunner, &repo)?;
    Ok(merged
        .iter()
        .find(|p| p.branch == r.branch)
        .map(|p| p.number))
}

/// The state of the multi-repo task in `folder` with the repositories `repos` (the space's
/// `repos` field) and of each repository, for the dialog of "Clean up task" (#1440). Reads only.
#[tauri::command]
pub async fn multi_task_cleanup_plan(
    backend: tauri::State<'_, crate::Shared>,
    folder: String,
    repos: Vec<multi_task::TaskRepo>,
) -> Result<poimen_core::multi_task_cleanup::Plan, String> {
    let backend = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        poimen_core::multi_task_cleanup::plan(
            std::path::Path::new(&folder),
            &repos,
            &merged_of,
            &get_settings().trusted_projects,
            &worktree::BackendSpaces(backend.as_ref()),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Removes the multi-repo task in `folder` as a whole (`multi_task_cleanup::cleanup`): every
/// worktree, the task record and the folder, after the teardowns; its space is closed. Nothing is
/// removed when one repository fails a rule or `confirmed` lacks a needed confirmation. Local
/// spaces only; destructive, so only on a user action.
#[tauri::command]
pub async fn multi_task_cleanup(
    backend: tauri::State<'_, crate::Shared>,
    folder: String,
    repos: Vec<multi_task::TaskRepo>,
    confirmed: poimen_core::multi_task_cleanup::Confirmed,
) -> Result<poimen_core::multi_task_cleanup::Report, String> {
    let backend = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        poimen_core::multi_task_cleanup::cleanup(
            std::path::Path::new(&folder),
            &repos,
            &merged_of,
            &get_settings().trusted_projects,
            &worktree::BackendSpaces(backend.as_ref()),
            confirmed,
            &poimen_core::project_runner::SystemRunner,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Removes the worktrees, spaces and local branches of the repository of `dir` whose pull request
/// is merged (see `worktree::cleanup_merged`). The first task mode with a `cleanup` command replaces the
/// built-in removal. `focused_space` is never touched. Destructive, so only on a user action.
#[tauri::command]
pub async fn task_cleanup(
    backend: tauri::State<'_, crate::Shared>,
    dir: String,
    focused_space: Option<String>,
    skip_teardown: Option<bool>,
) -> Result<worktree::CleanupReport, String> {
    let backend = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        clean_up_merged(
            backend.as_ref(),
            &dir,
            focused_space.as_deref(),
            skip_teardown == Some(true),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// What `task_cleanup` does, on its blocking thread.
fn clean_up_merged(
    backend: &dyn Backend,
    dir: &str,
    focused_space: Option<&str>,
    skip_teardown: bool,
) -> Result<worktree::CleanupReport, String> {
    let root = worktree::main_worktree(std::path::Path::new(dir))?;
    let repo = worktree::cleanup_repo(&root)?;
    let merged = worktree::merged_prs(&poimen_core::github::SystemRunner, &repo)?;
    let settings = get_settings();
    worktree::cleanup_merged(
        &root,
        &merged,
        &settings.tasks,
        &settings.trusted_projects,
        &worktree::BackendSpaces(backend),
        focused_space,
        skip_teardown,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend_fake::FakeBackend;
    use crate::test_dir::TestDir;

    #[test]
    fn a_cleanup_without_a_github_origin_says_what_it_needs_and_what_to_do() {
        let dir = TestDir::new("pb-cleanup-");
        let git = |args: &[&str]| {
            let out = crate::test_env::command("git", &*dir)
                .current_dir(&*dir)
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}");
        };
        git(&["init", "-q"]);
        git(&[
            "remote",
            "add",
            "origin",
            "https://dev.azure.com/acme/web/_git/web",
        ]);

        let result = clean_up_merged(&FakeBackend::default(), dir.to_str().unwrap(), None, false);

        assert_eq!(
            result.unwrap_err(),
            "the repository has no GitHub origin. Clean up merged tasks matches the merged pull \
             requests of GitHub; a worktree can be removed from its space with \
             `git worktree remove <path>`"
        );
    }
}
