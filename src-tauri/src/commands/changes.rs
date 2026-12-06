//! The Changes tab and git sync commands.

use std::collections::HashMap;

use serde_json::json;
use tauri::{AppHandle, Emitter};

use poimen_core::git;

use crate::{changes, git_sync, home_dir};

/// The changed files of the worktree `dir` against its base or `HEAD` (read-only git).
#[tauri::command]
pub(crate) async fn changes_list(
    dir: String,
    scope: changes::Scope,
    stack_base: Option<String>,
) -> Result<changes::ChangeList, String> {
    tauri::async_runtime::spawn_blocking(move || {
        changes::list(&dir, scope, stack_base.as_deref(), home_dir().as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Writes review comments to a new `.agents/state/comments-<timestamp>.md` of the worktree `dir`
/// (excluded from git) and returns its absolute path.
#[tauri::command]
pub(crate) async fn changes_write_comments(dir: String, content: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        changes::write_comments(&dir, &content, home_dir().as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// `git fetch --prune` of the repository containing `dir`.
#[tauri::command]
pub(crate) async fn git_fetch(dir: String) -> Result<git_sync::Outcome, String> {
    tauri::async_runtime::spawn_blocking(move || git_sync::fetch(&dir, home_dir().as_deref()))
        .await
        .map_err(|e| e.to_string())?
}

/// `git pull --ff-only` of the repository containing `dir`; refusals come back as the error.
#[tauri::command]
pub(crate) async fn git_pull(dir: String) -> Result<git_sync::Outcome, String> {
    tauri::async_runtime::spawn_blocking(move || git_sync::pull(&dir, home_dir().as_deref()))
        .await
        .map_err(|e| e.to_string())?
}

/// Fetches every repository below `dir`; `git-sync-progress` events carry `{ done, total, path }`.
#[tauri::command]
pub(crate) async fn git_fetch_all(
    app: AppHandle,
    dir: String,
) -> Result<git_sync::Summary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        git_sync::fetch_all(&dir, home_dir().as_deref(), |done, total, path| {
            let _ = app.emit(
                "git-sync-progress",
                json!({ "done": done, "total": total, "path": path }),
            );
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Branch and worktree flag per directory (read-only `git rev-parse`).
#[tauri::command]
pub(crate) async fn repo_info(dirs: Vec<String>) -> Result<HashMap<String, git::RepoInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || git::infos(dirs))
        .await
        .map_err(|e| e.to_string())
}
