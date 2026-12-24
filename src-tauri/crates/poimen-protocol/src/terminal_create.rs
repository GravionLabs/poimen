//! `terminal.create`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Placement;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalCreate {
    pub space_id: String,
    /// Defaults to the cwd of the space.
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    /// Program and arguments, never through a shell; defaults to the user's `$SHELL`.
    #[serde(default)]
    pub command: Option<Vec<String>>,
    #[serde(default)]
    pub cols: Option<u16>,
    #[serde(default)]
    pub rows: Option<u16>,
    /// Extra environment, added after the server's own variables (`POIMEN_SOCKET`, `POIMEN_TERMINAL_ID` stay).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Becomes `Terminal.started_by` (#982).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_by: Option<String>,
    /// Becomes `Terminal.run` (#744): the agent-events run of a scripted session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// Becomes `Terminal.task` (#744): the task of that run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// Where the client wants the terminal's tab (#744, ADR 0010). Reserved: the server accepts
    /// it and keeps no placement yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<Placement>,
    /// The terminal runs a worker in a task worktree (`start_agent` with `worktree`, #1556): the
    /// server removes a worktree it created once its work is over (ADR 0027). Additive: an older
    /// server ignores it and removes nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_worktree: Option<WorkerWorktree>,
    /// Read only from a sandboxed caller, whose terminals always run in a sandbox (ADR 0044).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<crate::sandbox::SandboxWish>,
}

/// The task worktree a worker runs in (`TerminalCreate.worker_worktree`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerWorktree {
    /// The top directory of the linked worktree.
    pub path: String,
    /// This start made the worktree. Only such a worktree is ever removed; a reused one is only
    /// counted to the record poimen already has of it.
    #[serde(default)]
    pub created: bool,
    /// The space of the terminal was made for this start on the worktree (`new_space`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub new_space: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worker_worktree_parses_and_is_absent_by_default() {
        let plain: TerminalCreate = serde_json::from_str(r#"{"space_id":"s1"}"#).unwrap();
        assert_eq!(plain.worker_worktree, None);
        assert!(
            !serde_json::to_string(&plain)
                .unwrap()
                .contains("worker_worktree")
        );
        let worker: TerminalCreate = serde_json::from_str(
            r#"{"space_id":"s1","worker_worktree":{"path":"/r/.worktrees/x","created":true}}"#,
        )
        .unwrap();
        assert_eq!(
            worker.worker_worktree,
            Some(WorkerWorktree {
                path: "/r/.worktrees/x".into(),
                created: true,
                new_space: false,
            })
        );
    }
}
