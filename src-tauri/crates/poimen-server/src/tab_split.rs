//! `tab.split`.

use std::sync::Arc;

use poimen_protocol::{TabSplit, TerminalCreate};
use serde_json::json;

use crate::tab_ops::running_terminal;
use crate::{ApiResult, Inner, Shared, invalid, lock, not_found, start_terminal};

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
    let inner = lock(&shared.inner);
    let target = running_terminal(&inner, &p.terminal_id)?.clone();
    let has_leaf = |inner: &Inner| {
        running_terminal(inner, &p.terminal_id)?;
        match inner.layout.tab_of(&p.terminal_id) {
            Some(_) => Ok(()),
            None => Err(not_found("leaf of terminal", &p.terminal_id)),
        }
    };
    has_leaf(&inner)?;
    let (mut inner, terminal) = start_terminal(
        shared,
        inner,
        TerminalCreate {
            space_id: target.space_id.clone(),
            cwd: Some(p.cwd.unwrap_or(target.cwd)),
            name: p.name,
            command: p.command,
            env: p.env,
            started_by: p.started_by,
            ..Default::default()
        },
        None,
        has_leaf,
    )?;
    let split_id = shared.new_id("split");
    let events = inner
        .layout
        .split(&p.terminal_id, &terminal.id, p.direction, ratio, split_id)?;
    shared.apply(&inner, events);
    // Its tab now: the split terminal may have moved while the new one started.
    let tab = inner.layout.tab_of(&terminal.id).cloned();
    drop(inner);
    if let Some(worktree) = worktree {
        shared.worker_started(&terminal.id, &terminal.space_id, &worktree);
    }
    Ok(json!({ "tab": tab, "terminal": terminal }))
}
