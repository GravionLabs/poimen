//! `worktree.create` (#282) and `worktree.cleanup` (#284).

use std::path::Path;
use std::sync::Arc;

use poimen_core::repos;
use poimen_core::snapshot::{self, Snapshot};
use poimen_core::trust::Trust;
use poimen_core::{branch_worktree, worktree};
use poimen_protocol::{
    self as proto, ErrorCode, SpaceClose, WorktreeCleanup, WorktreeCleanupResult, WorktreeCreate,
    WorktreeCreateResult,
};
use serde_json::{Value, json};

use crate::space_ops::space_close;
use crate::{ApiResult, Shared};

/// `worktree.create` (#282): `task_worktree` of #190 through `poimen_core::worktree`, with the
/// task modes of the user config and the trusted project file.
pub(crate) fn worktree_create(shared: &Arc<Shared>, p: WorktreeCreate) -> ApiResult {
    if !Path::new(&p.repo_dir).is_dir() {
        return Err((
            ErrorCode::InvalidParams,
            format!("{} is not a directory", p.repo_dir),
        ));
    }
    let records = &shared.sandbox_records();
    if p.branch.is_some() || p.git_ref.is_some() {
        let home = shared.home.as_deref();
        let dir = poimen_core::tasks::for_dir_with(records, home, &p.repo_dir)
            .modes
            .worktree_dir;
        let made = match (&p.branch, &p.git_ref) {
            (Some(branch), _) => {
                branch_worktree::for_branch(records, &p.repo_dir, branch, None, &dir)
                    .map(|wt| (wt.path, wt.branch, wt.created))
            }
            (None, git_ref) => {
                let git_ref = git_ref.as_deref().unwrap_or_default();
                branch_worktree::for_ref(records, &p.repo_dir, git_ref, &dir)
                    .map(|wt| (wt.path, String::new(), true))
            }
        };
        let (path, branch, created) = made.map_err(|e| (ErrorCode::Internal, e))?;
        return Ok(json!(WorktreeCreateResult {
            path,
            branch,
            created,
        }));
    }
    let issue = worktree::Issue {
        nr: p.issue.nr,
        title: p.issue.title,
        url: p.issue.url,
    };
    match worktree::task_worktree(
        records,
        shared.home.as_deref(),
        &p.repo_dir,
        &issue,
        &p.mode,
    ) {
        Ok(wt) => Ok(json!(WorktreeCreateResult {
            path: wt.path,
            branch: wt.branch,
            created: wt.created,
        })),
        Err(worktree::TaskWorktreeError::UnknownMode(m)) => Err((ErrorCode::InvalidParams, m)),
        Err(worktree::TaskWorktreeError::Failed(m)) => Err((ErrorCode::Internal, m)),
    }
}

/// `worktree.cleanup` (#284): "Clean up merged tasks" of #192 in the clone of `owner/repo` under
/// `reposDir`, through `poimen_core::worktree::cleanup_merged` with the task modes and trusted
/// projects of the user config of this machine. Spaces of this server inside a removed worktree
/// are closed like `space.close`. No clone is `{path: null}` and nothing happens; anything else at
/// the path is `conflict`. Runs on the connection's thread, the server lock taken only to read or
/// close spaces.
pub(crate) fn worktree_cleanup(shared: &Arc<Shared>, p: WorktreeCleanup) -> ApiResult {
    let home = shared.home.as_deref();
    let template = repos::user_repos_dir(home);
    let roots = poimen_core::source_roots::user_roots(home);
    let path = match repos::locate(home, &template, &roots, p.owner.trim(), p.repo.trim()) {
        Ok(Some(path)) => path,
        Ok(None) => return Ok(json!(WorktreeCleanupResult::default())),
        Err(repos::EnsureError::Invalid(m)) => return Err((ErrorCode::InvalidParams, m)),
        Err(repos::EnsureError::Occupied(m)) => return Err((ErrorCode::Conflict, m)),
        Err(repos::EnsureError::Failed(m)) => return Err((ErrorCode::Internal, m)),
    };
    let records = &shared.sandbox_records();
    let root =
        worktree::main_worktree_with(records, &path).map_err(|e| (ErrorCode::Internal, e))?;
    let config = home
        .and_then(|h| std::fs::read_to_string(poimen_core::settings::config_path(h)).ok())
        .and_then(|t| poimen_core::jsonc::from_str::<Value>(&t).ok())
        .unwrap_or(Value::Null);
    let user = poimen_core::tasks::user_modes(&config, &mut Vec::new());
    let trusted = home
        .map(poimen_core::settings::trusted_projects)
        .unwrap_or_default();
    let merged: Vec<worktree::MergedPr> = p
        .merged
        .into_iter()
        .map(|m| worktree::MergedPr {
            branch: m.branch,
            number: m.number,
            head: None,
        })
        .collect();
    let report = worktree::cleanup_merged(
        &root,
        &merged,
        &user,
        Trust {
            projects: &trusted,
            records,
        },
        &ServerSpaces(shared),
        p.focused_space.as_deref(),
        p.skip_teardown,
    )
    .map_err(|e| (ErrorCode::Internal, e))?;
    Ok(json!(WorktreeCleanupResult {
        path: Some(path.to_string_lossy().into_owned()),
        removed: report
            .removed
            .into_iter()
            .map(|r| proto::CleanupRemoved {
                path: r.path,
                branch: r.branch,
                pr: r.pr,
                branch_deleted: r.branch_deleted,
                note: r.note,
            })
            .collect(),
        left: report
            .left
            .into_iter()
            .map(|l| proto::CleanupLeft {
                path: l.path,
                branch: l.branch,
                pr: l.pr,
                reason: l.reason,
                command: l.command,
            })
            .collect(),
        teardown_untrusted: report.teardown_untrusted,
    }))
}

/// The spaces of this server as the cleanup sees them: every terminal with its space and start
/// directory, every space with its own `cwd`.
struct ServerSpaces<'a>(&'a Shared);

impl worktree::Spaces for ServerSpaces<'_> {
    fn view(&self) -> Result<Snapshot, String> {
        // A terminal that starts right now may work in a worktree that would go.
        let inner = self.0.lock_after_starts(|_| true);
        let terminals = inner
            .terminals
            .iter()
            .map(|t| snapshot::Terminal {
                space_id: t.info.space_id.clone(),
                cwd: Some(t.info.cwd.clone()),
                ..snapshot::Terminal::default()
            })
            .collect();
        let spaces = inner
            .layout
            .spaces
            .iter()
            .map(|s| snapshot::Space {
                space_id: s.id.clone(),
                cwd: Some(s.cwd.clone()),
                ..snapshot::Space::default()
            })
            .collect();
        Ok(Snapshot {
            spaces,
            terminals,
            tabs: Vec::new(),
        })
    }

    fn close_space(&self, id: &str) -> Result<(), String> {
        space_close(
            self.0,
            SpaceClose {
                space_id: id.to_owned(),
            },
        )
        .map(|_| ())
        .map_err(|(_, m)| m)
    }
}
