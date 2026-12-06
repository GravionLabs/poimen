//! `repo.ensure` (#282), `repo.list` and `repo.clone` (#1717): the repositories of a source root of the user config on
//! this machine and the clone of one of them below the root (ADR 0030).

use std::sync::Arc;

use poimen_core::azure_devops::Client;
use poimen_core::repo_list::{self, SharedAz, Tools};
use poimen_core::repos;
use poimen_core::repos::EnsureError;
use poimen_core::source_roots::{self, SourceRoot};
use poimen_protocol::{ErrorCode, RepoClone, RepoEnsure, RepoEnsureResult, RepoList};
use serde_json::json;

use crate::{ApiResult, Request, Shared, parsed};

/// Handles `repo.ensure`, `repo.list` and `repo.clone`.
pub(crate) fn dispatch(method: &str, shared: &Arc<Shared>, request: &Request) -> ApiResult {
    match method {
        "repo.ensure" => repo_ensure(shared, parsed(request)?),
        "repo.list" => repo_list(shared, parsed(request)?),
        "repo.clone" => repo_clone(shared, parsed(request)?),
        other => Err((ErrorCode::UnknownMethod, format!("unknown method {other}"))),
    }
}

fn failure(e: EnsureError) -> (ErrorCode, String) {
    match e {
        EnsureError::Invalid(m) => (ErrorCode::InvalidParams, m),
        EnsureError::Occupied(m) => (ErrorCode::Conflict, m),
        EnsureError::Failed(m) => (ErrorCode::Internal, m),
    }
}

/// The root of the user config whose path is `path`.
fn root_of(shared: &Shared, path: &str) -> Result<SourceRoot, (ErrorCode, String)> {
    let home = shared.home.as_deref();
    let roots = source_roots::user_roots(home);
    source_roots::root_at(path.trim(), &roots, home)
        .cloned()
        .ok_or_else(|| {
            (
                ErrorCode::NotFound,
                format!("{path} is not a source root of this machine"),
            )
        })
}

/// Runs `f` with the providers' tools of this server. No server lock is held: a listing and a
/// clone take long.
fn with_tools<T>(
    shared: &Arc<Shared>,
    f: impl FnOnce(&Tools) -> Result<T, EnsureError>,
) -> Result<T, (ErrorCode, String)> {
    let gh = Arc::clone(&shared.gh.read().unwrap_or_else(|e| e.into_inner()));
    let git = Arc::clone(&shared.git.read().unwrap_or_else(|e| e.into_inner()));
    let az = Client::new(SharedAz(Arc::clone(
        &shared.az.read().unwrap_or_else(|e| e.into_inner()),
    )));
    let tools = Tools {
        gh: gh.as_ref(),
        az: &az,
        git: git.as_ref(),
        home: shared.home.as_deref(),
    };
    f(&tools).map_err(failure)
}

/// `repo.list`: the repositories of the root and which of them are cloned below it. Reads only.
pub(crate) fn repo_list(shared: &Arc<Shared>, p: RepoList) -> ApiResult {
    let root = root_of(shared, &p.path)?;
    let listing = with_tools(shared, |tools| repo_list::list(tools, &root))?;
    Ok(json!(listing))
}

/// `repo.clone`: the repository `name` of the root cloned to `<root>/<folder>`; an existing
/// directory that is not a clone of it is `conflict` and stays untouched.
pub(crate) fn repo_clone(shared: &Arc<Shared>, p: RepoClone) -> ApiResult {
    let root = root_of(shared, &p.path)?;
    let done = with_tools(shared, |tools| repo_list::clone(tools, &root, &p.name))?;
    Ok(json!(done))
}

/// `repo.ensure` (#282): the clone of `owner/repo` under `reposDir` of the user config, cloned
/// with `gh repo clone` when absent and fetched when present; anything else at its path is
/// `conflict` and stays untouched. Runs on the connection's thread, without the server lock.
pub(crate) fn repo_ensure(shared: &Arc<Shared>, p: RepoEnsure) -> ApiResult {
    let home = shared.home.as_deref();
    let template = repos::user_repos_dir(home);
    let gh = Arc::clone(&shared.gh.read().unwrap_or_else(|e| e.into_inner()));
    let roots = poimen_core::source_roots::user_roots(home);
    match repos::ensure(
        gh.as_ref(),
        home,
        &template,
        &roots,
        p.owner.trim(),
        p.repo.trim(),
    ) {
        Ok(done) => Ok(json!(RepoEnsureResult {
            path: done.path,
            cloned: done.cloned,
        })),
        Err(repos::EnsureError::Invalid(m)) => Err((ErrorCode::InvalidParams, m)),
        Err(repos::EnsureError::Occupied(m)) => Err((ErrorCode::Conflict, m)),
        Err(repos::EnsureError::Failed(m)) => Err((ErrorCode::Internal, m)),
    }
}
