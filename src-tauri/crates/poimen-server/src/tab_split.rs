//! `tab.split`.

use std::sync::Arc;

use poimen_protocol::{ErrorCode, TabSplit, TerminalCreate};
use serde_json::json;

use crate::tab_ops::running_terminal;
use crate::{ApiResult, Shared, invalid, lock, spawn_terminal, tab_json};

/// `tab.split`: a new terminal (cwd of the split one by default) as the second child of a split
/// that takes the place of the leaf. `started_by` and `worker_worktree` act as in `terminal.create`
/// (#1549).
pub(crate) fn tab_split(shared: &Arc<Shared>, p: TabSplit) -> ApiResult {
    let ratio = p.ratio.unwrap_or(poimen_protocol::DEFAULT_SPLIT_RATIO);
    if !poimen_protocol::valid_ratio(ratio) {
        return Err(invalid(format!(
            "ratio {ratio} must be above 0 and below 1"
        )));
    }
    let worktree = p.worker_worktree;
    let mut inner = lock(&shared.inner);
    let target = running_terminal(&inner, &p.terminal_id)?.clone();
    let tab_id = inner
        .layout
        .tab_of(&p.terminal_id)
        .map(|t| t.tab_id.clone())
        .ok_or_else(|| {
            (
                ErrorCode::Internal,
                format!("terminal {} has no leaf", p.terminal_id),
            )
        })?;
    let terminal = spawn_terminal(
        shared,
        &mut inner,
        TerminalCreate {
            space_id: target.space_id.clone(),
            cwd: Some(p.cwd.unwrap_or(target.cwd)),
            name: p.name,
            command: p.command,
            env: p.env,
            started_by: p.started_by,
            ..Default::default()
        },
    )?;
    let split_id = shared.new_id("split");
    let events = inner
        .layout
        .split(&p.terminal_id, &terminal.id, p.direction, ratio, split_id)?;
    shared.apply(&inner, events);
    let tab = tab_json(&inner, &tab_id);
    drop(inner);
    if let Some(worktree) = worktree {
        shared.worker_started(&terminal.id, &terminal.space_id, &worktree);
    }
    Ok(json!({ "tab": tab, "terminal": terminal }))
}
