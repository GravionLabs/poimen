//! The `worktree` argument of `start_agent` (#981).

use std::path::Path;

use poimen_client::Client;
use poimen_client::protocol::{
    SpaceCreate, SpaceCreateResult, TerminalStatus, WorkerWorktree, WorktreeCreate,
};
use serde_json::Value;

use super::{Env, Fail, server_error};

/// The `worktree` argument of `start_agent`: a task worktree of an issue, or of a branch.
pub(super) enum WorktreeSpec {
    Issue {
        nr: u64,
        title: String,
        mode: String,
    },
    Branch(String),
    /// A new worktree detached at a commit or ref, no branch (#1586).
    Ref(String),
}

impl WorktreeSpec {
    pub(super) fn parse(value: Option<&Value>) -> Result<Option<Self>, Fail> {
        let Some(value) = value.filter(|v| !v.is_null()) else {
            return Ok(None);
        };
        let bad = |m: &str| Fail::Tool(format!("bad argument `worktree`: {m}"));
        let obj = value
            .as_object()
            .ok_or_else(|| bad("expected {issue}, {branch} or {ref}"))?;
        let known = ["issue", "title", "mode", "branch", "ref"];
        if let Some(k) = obj.keys().find(|k| !known.contains(&k.as_str())) {
            return Err(Fail::Tool(format!("unknown parameter `worktree.{k}`")));
        }
        match (obj.get("issue"), obj.get("branch"), obj.get("ref")) {
            (Some(n), None, None) => {
                let nr = n
                    .as_u64()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| bad("`issue` is an issue number"))?;
                let str_of = |k: &str| obj.get(k).and_then(Value::as_str).map(str::trim);
                Ok(Some(Self::Issue {
                    nr,
                    title: str_of("title").unwrap_or_default().to_owned(),
                    mode: str_of("mode")
                        .filter(|m| !m.is_empty())
                        .unwrap_or("agent")
                        .to_owned(),
                }))
            }
            (None, Some(b), None) => {
                let branch = b.as_str().map(str::trim).filter(|b| !b.is_empty());
                let branch = branch.ok_or_else(|| bad("`branch` is a branch name"))?;
                if branch.contains(['{', '}']) {
                    return Err(bad("`branch` has no placeholders"));
                }
                Ok(Some(Self::Branch(branch.to_owned())))
            }
            (None, None, Some(r)) => {
                let git_ref = r.as_str().map(str::trim).filter(|r| !r.is_empty());
                let git_ref = git_ref.ok_or_else(|| bad("`ref` is a commit or a ref"))?;
                Ok(Some(Self::Ref(git_ref.to_owned())))
            }
            _ => Err(bad("give exactly one of `issue`, `branch` and `ref`")),
        }
    }

    pub(super) fn describe(&self) -> String {
        match self {
            Self::Issue { nr, .. } => format!("issue #{nr}"),
            Self::Branch(b) => format!("branch {b}"),
            Self::Ref(r) => format!("detached at {r}"),
        }
    }
}

/// A worktree of `spec` and, when it was asked for, the space made on it.
pub(super) struct WorktreeSpace {
    /// The new space on the worktree; `None` when the worker opens in the source space (#1515).
    pub(super) space: Option<poimen_client::protocol::Space>,
    pub(super) path: String,
    /// `None` for a worktree detached at a ref.
    pub(super) branch: Option<String>,
    pub(super) created: bool,
}

/// Creates or reuses the worktree of `spec` for the repository of `repo_dir` (the rules of
/// `task_worktree`; an existing worktree of the branch is returned as is) and, with `new_space`,
/// a space on it. `before_space` sees the worktree path and whether this call created it before
/// any space is made; its error makes no space. `sandboxed`: the caller runs in a sandbox.
pub(super) fn make_worktree_space(
    client: &Client,
    env: &Env,
    repo_dir: &str,
    spec: &WorktreeSpec,
    (new_space, sandboxed): (bool, bool),
    before_space: impl FnOnce(&str, bool) -> Result<(), Fail>,
) -> Result<WorktreeSpace, Fail> {
    let at = |branch: Option<&String>, git_ref: Option<&String>| {
        let params = WorktreeCreate {
            repo_dir: repo_dir.to_owned(),
            branch: branch.cloned(),
            git_ref: git_ref.cloned(),
            ..WorktreeCreate::default()
        };
        let made = client.worktree_create(&params).map_err(server_error)?;
        let branch = Some(made.branch).filter(|b| !b.is_empty());
        Ok::<_, Fail>((made.path, branch, made.created))
    };
    let (path, branch, created) = match spec {
        // The sandbox writes neither the main checkout nor a place beside its own worktree.
        WorktreeSpec::Branch(branch) if sandboxed => at(Some(branch), None)?,
        WorktreeSpec::Ref(git_ref) if sandboxed => at(None, Some(git_ref))?,
        WorktreeSpec::Issue { nr, title, mode } => {
            let issue = poimen_client::protocol::TaskIssue {
                nr: *nr,
                title: title.clone(),
                url: String::new(),
            };
            let wt = client
                .create_worktree(repo_dir, issue, mode)
                .map_err(server_error)?;
            (wt.path, Some(wt.branch), wt.created)
        }
        WorktreeSpec::Branch(branch) => {
            let dir = poimen_core::tasks::for_dir(env.home.as_deref(), repo_dir)
                .modes
                .worktree_dir;
            let wt = poimen_core::branch_worktree::for_branch(
                &poimen_core::sandbox_roots::load(),
                repo_dir,
                branch,
                None,
                &dir,
            )
            .map_err(|e| Fail::Tool(format!("git worktree: {e}")))?;
            (wt.path, Some(wt.branch), wt.created)
        }
        WorktreeSpec::Ref(git_ref) => {
            let dir = poimen_core::tasks::for_dir(env.home.as_deref(), repo_dir)
                .modes
                .worktree_dir;
            let wt = poimen_core::branch_worktree::for_ref(
                &poimen_core::sandbox_roots::load(),
                repo_dir,
                git_ref,
                &dir,
            )
            .map_err(|e| Fail::Tool(format!("git worktree: {e}")))?;
            (wt.path, None, true)
        }
    };
    before_space(&path, created)?;
    let space = if new_space {
        let name = Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| branch.clone().unwrap_or_default());
        // The space of a started worker begins in the start lane of the board (#1605); an older
        // server ignores `status`, and without a start lane none is sent.
        let params = SpaceCreate {
            status: poimen_core::board_lanes::start_lane_of_home(env.home.as_deref()),
            ..SpaceCreate::empty(&name, &path)
        };
        match client.create_space_with(&params).map_err(server_error)? {
            SpaceCreateResult::Created(created) => Some(created.space),
            SpaceCreateResult::TrustRequired { .. } => {
                return Err(Fail::Tool(
                    "the server asked for trust on a bare space".into(),
                ));
            }
        }
    } else {
        None
    };
    Ok(WorktreeSpace {
        space,
        path,
        branch,
        created,
    })
}

impl WorktreeSpace {
    /// What the server needs to clean the worktree up after the worker (#1556).
    pub(super) fn worker(&self) -> WorkerWorktree {
        WorkerWorktree {
            path: self.path.clone(),
            created: self.created,
            new_space: self.space.is_some(),
        }
    }
}

/// A terminal of `space_id` that still runs in the worktree at `path`: the one whose tab a later
/// worker of the worktree splits (#1549).
pub(super) fn running_in(client: &Client, space_id: &str, path: &str) -> Option<String> {
    let terminals = client.list_terminals(None).ok()?;
    terminals
        .into_iter()
        .find(|t| {
            t.space_id == space_id && t.status != TerminalStatus::Exited && same_dir(&t.cwd, path)
        })
        .map(|t| t.id)
}

fn same_dir(a: &str, b: &str) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Whether a covered start may reuse the existing worktree at `path` without a question (#1452,
/// #1515): only when something is open on it (a space on it or a terminal working in it) and all
/// of it is already in the caller's grant `grant` (a lead starting again in its own worker's
/// worktree). A worktree with nothing open, or with a space the user opened, is not a new
/// worktree of the grant: the start asks per call.
pub(super) fn reuse_is_covered(client: &Client, grant: &str, path: &str) -> bool {
    let (Ok(spaces), Ok(terminals), Ok(grants)) = (
        client.list_spaces(),
        client.list_terminals(None),
        client.agent_grants(),
    ) else {
        return false;
    };
    let Some(granted) = grants.grants.into_iter().find(|g| g.id == grant) else {
        return false;
    };
    let in_grant = |space: &str| granted.spaces.iter().any(|g| g.id == space);
    let mut open = spaces
        .iter()
        .filter(|s| same_dir(&s.cwd, path))
        .map(|s| s.id.as_str())
        .chain(
            terminals
                .iter()
                .filter(|t| same_dir(&t.cwd, path))
                .map(|t| t.space_id.as_str()),
        )
        .peekable();
    open.peek().is_some() && open.all(in_grant)
}

/// Whether a start under the rule (ADR 0026) may reuse the existing worktree at `path` without a
/// question: something is open on it, every terminal working in it or in a space on it is a
/// worker the caller started that way, and no space on it is without one. A worktree the user
/// opened, or one with nothing open, asks per call.
pub(super) fn own_worker_worktree(client: &Client, env: &Env, path: &str) -> bool {
    let Some(caller) = env.terminal_id.filter(|i| !i.is_empty()) else {
        return false;
    };
    let (Ok(spaces), Ok(terminals)) = (client.list_spaces(), client.list_terminals(None)) else {
        return false;
    };
    let on_path: Vec<_> = spaces.iter().filter(|s| same_dir(&s.cwd, path)).collect();
    if on_path
        .iter()
        .any(|s| !terminals.iter().any(|t| t.space_id == s.id))
    {
        return false;
    }
    let mut open = terminals
        .iter()
        .filter(|t| same_dir(&t.cwd, path) || on_path.iter().any(|s| s.id == t.space_id))
        .peekable();
    open.peek().is_some() && open.all(|t| client.owns_worktree_worker(caller, &t.id))
}
