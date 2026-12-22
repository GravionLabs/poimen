//! A server terminal in the backend-neutral snapshot.

use poimen_client::protocol::{Space, SpaceList, Tab, Terminal};
use poimen_core::snapshot as snap;

use super::{snap_status, status_of, worker};

/// A server terminal in the snapshot: `agent` (`claude`, `copilot`) and `agent_session.value` only when known.
pub(super) fn snapshot_terminal(
    terminal: &Terminal,
    space_id: &str,
    tab_id: &str,
) -> snap::Terminal {
    let agent = terminal.agent.as_ref();
    let message = agent.and_then(|a| a.message.clone());
    snap::Terminal {
        terminal_id: terminal.id.clone(),
        tab_id: tab_id.to_owned(),
        space_id: space_id.to_owned(),
        agent: agent
            .and_then(|a| a.agent.clone())
            .filter(|a| !a.is_empty()),
        hook_agent: terminal.hook_agent_kind().map(str::to_owned),
        agent_session: agent
            .and_then(|a| a.session_id.clone())
            .map(|value| snap::AgentSessionRef { value: Some(value) }),
        agent_status: status_of(terminal),
        hibernated: terminal.hibernated.is_some(),
        ended: terminal.from_history,
        paused: terminal.paused.clone(),
        started_by: terminal.started_by.clone(),
        account: terminal.account.clone(),
        sandbox: terminal.sandbox.clone(),
        run: terminal.run.clone(),
        task: terminal.task.clone(),
        agent_message_at: message.as_ref().and(agent.and_then(|a| a.message_at)),
        agent_message: message,
        agent_reported_at: agent.and_then(|a| a.reported_at),
        agent_status_since: agent.and_then(|a| a.status_since),
        agent_silent_since: agent.and_then(|a| a.silent_since),
        agent_seen_at: agent.and_then(|a| a.seen_at),
        agent_progress: agent.and_then(|a| a.progress),
        agent_kind: agent.and_then(|a| a.kind.clone()),
        agent_question: agent.and_then(|a| a.question.clone()),
        agent_tone: agent.and_then(|a| a.tone.clone()),
        agent_title: agent.and_then(|a| a.title.clone()),
        // The model the hooks reported follows a switch; the command line is the fallback.
        model: agent
            .and_then(|a| a.model.clone())
            .or_else(|| worker::fields(terminal).model),
        records: terminal
            .records
            .iter()
            .map(|r| snap::ChildRecord {
                id: r.id.clone(),
                status: snap_status(r.status),
                app: r.app.clone(),
                message: r.message.clone(),
                progress: r.progress,
                kind: r.kind.clone(),
                tone: r.tone.clone(),
                title: r.title.clone(),
            })
            .collect(),
        cwd: Some(terminal.cwd.clone()),
        // The label is set only once renamed: the default is the directory name the sidebar shows.
        label: (terminal.name != default_name(&terminal.cwd)).then(|| terminal.name.clone()),
        tokens: terminal.tokens.clone(),
        // The restart confirmation names only the terminals a restart ends.
        survives_restart: terminal.survives_restart,
        memory_bytes: terminal.memory_bytes,
        memory_kind: terminal.memory_kind,
        cpu_percent: terminal.cpu_percent,
        listening_ports: terminal.listening_ports.clone(),
        program: terminal.program.clone(),
        // The mark on a terminal whose host is older than the bundled one (#606).
        host_version: terminal
            .host_bundled_version
            .as_ref()
            .and(terminal.host_version.clone()),
        host_bundled_version: terminal
            .host_version
            .as_ref()
            .and(terminal.host_bundled_version.clone()),
        ..worker::fields(terminal)
    }
}

/// The 1-based number of the record at `index`.
pub(super) fn number(index: usize) -> u32 {
    u32::try_from(index + 1).unwrap_or(u32::MAX)
}

/// The tabs of `space`: those of its `tabs` order first, then any other tab of the space.
pub(super) fn tabs_of<'a>(layout: &'a SpaceList, space: &Space) -> Vec<&'a Tab> {
    let mine = |t: &&Tab| t.space_id == space.id;
    let mut ordered: Vec<&Tab> = space
        .tabs
        .iter()
        .filter_map(|id| layout.tabs.iter().filter(mine).find(|t| &t.tab_id == id))
        .collect();
    for tab in layout.tabs.iter().filter(mine) {
        if !ordered.iter().any(|t| t.tab_id == tab.tab_id) {
            ordered.push(tab);
        }
    }
    ordered
}

/// The name of a terminal without a label: the last segment of its directory.
pub(super) fn default_name(cwd: &str) -> String {
    cwd.trim_end_matches('/')
        .rsplit('/')
        .find(|s| !s.is_empty())
        .unwrap_or("terminal")
        .to_owned()
}
