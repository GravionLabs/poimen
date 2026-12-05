//! `repo_list` and `repo_clone` (#1717): the repositories of a source root of this computer and
//! the clone of one of them, asked of the local poimen-server (`repo.list`, `repo.clone`).

use poimen_client::protocol::{RepoCloneResult, RepoListResult};
use tauri::State;

use crate::Shared;

fn client(backend: &Shared) -> Result<&poimen_client::Client, String> {
    backend
        .agent_client()
        .ok_or_else(|| "this backend cannot list repositories".to_owned())
}

/// The server's own message (it names the path or the fix), not the code in front of it.
fn text(e: poimen_client::ClientError) -> String {
    match e {
        poimen_client::ClientError::Server { message, .. } => message,
        other => other.to_string(),
    }
}

/// The repositories of the source root at `path` and which of them are cloned below it.
#[tauri::command]
pub(crate) async fn repo_list(
    backend: State<'_, Shared>,
    path: String,
) -> Result<RepoListResult, String> {
    let backend = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || client(&backend)?.list_repos(&path).map_err(text))
        .await
        .map_err(|e| e.to_string())?
}

/// Clones the repository `name` of the source root at `path` to `<root>/<folder>`.
#[tauri::command]
pub(crate) async fn repo_clone(
    backend: State<'_, Shared>,
    path: String,
    name: String,
) -> Result<RepoCloneResult, String> {
    let backend = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        client(&backend)?.clone_repo(&path, &name).map_err(text)
    })
    .await
    .map_err(|e| e.to_string())?
}
