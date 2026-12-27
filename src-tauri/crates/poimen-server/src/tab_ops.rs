//! The small tab requests: `tab.create`, `tab.rename`, `tab.move`, `tab.resize_split`, `tab.focus` and `tab.close`, and the helpers that
//! publish events, end a closed terminal and drop one that has no leaf.

use serde_json::json;

use poimen_protocol::{
    TabClose, TabCreate, TabFocus, TabMove, TabRename, TabResizeSplit, TerminalClose,
    TerminalCreate, TerminalRename,
};

use crate::{
    ApiResult, Inner, Shared, TerminalEntry, held, invalid, lock, not_found, require_name, scripts,
    start_terminal, tab_json, terminal_mut,
};
use poimen_protocol::{ErrorCode, Event, Terminal, TerminalStatus};

pub(super) fn tab_rename(shared: &Shared, p: TabRename) -> ApiResult {
    let name = require_name(&p.name)?;
    let mut inner = lock(&shared.inner);
    let events = inner.layout.rename(&p.tab_id, name)?;
    shared.apply(&inner, events);
    Ok(json!({ "tab": tab_json(&inner, &p.tab_id) }))
}

pub(super) fn tab_resize_split(shared: &Shared, p: TabResizeSplit) -> ApiResult {
    let mut inner = lock(&shared.inner);
    let events = inner.layout.resize_split(&p.tab_id, &p.split_id, p.ratio)?;
    shared.apply(&inner, events);
    Ok(json!({ "tab": tab_json(&inner, &p.tab_id) }))
}

pub(super) fn terminal_rename(shared: &Shared, p: TerminalRename) -> ApiResult {
    let name = require_name(&p.name)?;
    let mut inner = lock(&shared.inner);
    let entry = terminal_mut(&mut inner, &p.terminal_id)?;
    entry.info.name = name;
    let terminal = entry.info.clone();
    shared.publish(Event::TerminalRenamed {
        terminal: terminal.clone(),
    });
    shared.persist(&inner);
    Ok(json!({ "terminal": terminal }))
}

pub(super) fn tab_move(shared: &Shared, p: TabMove) -> ApiResult {
    let mut inner = lock(&shared.inner);
    let events = inner.layout.move_tab(&p.tab_id, p.index)?;
    shared.apply(&inner, events);
    let tab = inner.layout.tab(&p.tab_id)?;
    Ok(json!({ "tab": tab, "space": inner.layout.space(&tab.space_id)? }))
}

/// `tab.focus`: shared by every client, the last one wins.
pub(super) fn tab_focus(shared: &Shared, p: TabFocus) -> ApiResult {
    let mut inner = lock(&shared.inner);
    let events = inner.layout.focus(&p.tab_id, p.terminal_id.as_deref())?;
    shared.apply(&inner, events);
    let tab = inner.layout.tab(&p.tab_id)?;
    Ok(json!({ "tab": tab, "space": inner.layout.space(&tab.space_id)? }))
}

pub(crate) fn publish_all(shared: &Shared, events: Vec<Event>) {
    for event in events {
        shared.publish(event);
    }
}

/// Ends a terminal taken out of the list: its attachments, its process, `terminal.closed`. The
/// caller removes its leaf.
pub(crate) fn close_entry(shared: &Shared, entry: TerminalEntry) {
    shared.close_access(entry.access.as_ref());
    shared.verify_abandoned(&entry.info);
    held::discard(entry.held.as_ref());
    scripts::terminal_ended(shared, &entry.info.id, shared.clock_ms());
    entry.stream.closed();
    if let Some(host) = entry.host {
        host.kill();
    }
    // A host that has not answered yet is ended when it does.
    if let Some(late) = entry.hostless.and_then(|h| h.late) {
        late.close();
    }
    // The terminal is gone: so is what it printed (#1196).
    shared.history.remove(&entry.info.id);
    shared.publish(Event::TerminalClosed {
        terminal_id: entry.info.id,
        space_id: entry.info.space_id,
    });
}

/// Closes a terminal that is not in any leaf yet (`terminal.closed`).
pub(crate) fn drop_terminal(shared: &Shared, inner: &mut Inner, terminal_id: &str) {
    if let Some(i) = inner
        .terminals
        .iter()
        .position(|t| t.info.id == terminal_id)
    {
        let entry = inner.terminals.remove(i);
        close_entry(shared, entry);
    }
}

pub(super) fn terminal_close(shared: &Shared, p: TerminalClose) -> ApiResult {
    let mut inner = lock(&shared.inner);
    let index = inner
        .terminals
        .iter()
        .position(|t| t.info.id == p.terminal_id)
        .ok_or_else(|| not_found("terminal", &p.terminal_id))?;
    let entry = inner.terminals.remove(index);
    close_entry(shared, entry);
    let events = inner.layout.remove_terminal(&p.terminal_id);
    publish_all(shared, events);
    shared.persist(&inner);
    Ok(json!({}))
}

/// `tab.close`: closes the terminals of the tab (`terminal.closed` each), then the tab.
pub(super) fn tab_close(shared: &Shared, p: TabClose) -> ApiResult {
    let mut inner = lock(&shared.inner);
    let terminals: Vec<String> = inner
        .layout
        .tab(&p.tab_id)?
        .root
        .terminal_ids()
        .into_iter()
        .map(str::to_string)
        .collect();
    let (closing, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut inner.terminals)
        .into_iter()
        .partition(|t| terminals.contains(&t.info.id));
    inner.terminals = keep;
    for entry in closing {
        close_entry(shared, entry);
    }
    let (_, events) = inner.layout.remove_tab(&p.tab_id)?;
    shared.apply(&inner, events);
    Ok(json!({}))
}

/// `tab.create`: a new tab at the end of the space, with the given terminal (moved out of its
/// tab) or a new one.
pub(super) fn tab_create(shared: &std::sync::Arc<Shared>, p: TabCreate) -> ApiResult {
    let name = p.name.as_deref().map(require_name).transpose()?;
    let mut inner = lock(&shared.inner);
    inner.layout.space(&p.space_id)?;
    let mut events = Vec::new();
    let terminal = match &p.terminal_id {
        Some(id) => {
            let terminal = running_terminal(&inner, id)?.clone();
            if terminal.space_id != p.space_id {
                return Err(invalid(format!(
                    "terminal {id} belongs to space {}",
                    terminal.space_id
                )));
            }
            events.extend(inner.layout.remove_terminal(id));
            terminal
        }
        None => {
            let new = TerminalCreate {
                space_id: p.space_id.clone(),
                env: p.env.clone(),
                ..Default::default()
            };
            let (again, terminal) = start_terminal(shared, inner, new, None, |_| Ok(()))?;
            inner = again;
            terminal
        }
    };
    let tab_id = shared.new_id("tab");
    let name = name.unwrap_or_else(|| terminal.name.clone());
    events.extend(
        inner
            .layout
            .add_tab(&p.space_id, tab_id.clone(), name, &terminal.id)?,
    );
    shared.apply(&inner, events);
    Ok(json!({ "tab": tab_json(&inner, &tab_id), "terminal": terminal }))
}

/// The running terminal `terminal_id`: `not_found`, or `exited` (an exited terminal cannot move or split).
pub(crate) fn running_terminal<'a>(
    inner: &'a Inner,
    terminal_id: &str,
) -> Result<&'a Terminal, (ErrorCode, String)> {
    let entry = inner
        .terminals
        .iter()
        .find(|t| t.info.id == terminal_id)
        .ok_or_else(|| not_found("terminal", terminal_id))?;
    if entry.info.status == TerminalStatus::Exited {
        return Err((
            ErrorCode::Exited,
            format!("terminal {terminal_id} has exited"),
        ));
    }
    Ok(&entry.info)
}
