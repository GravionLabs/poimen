//! The terminal views of the read tools.

use serde_json::{Value, json};

pub(super) fn terminal_json(t: &poimen_client::protocol::Terminal) -> Value {
    let agent = t.agent.as_ref().map(|a| {
        json!({
            "kind": a.agent,
            "status": a.status,
            "tone": a.tone,
            "message": a.message,
        })
    });
    let mut v = json!({
        "id": t.id,
        "space": t.space_id,
        "name": t.name,
        "directory": t.cwd,
        "state": t.status,
        "agent": agent,
        "tokens": t.tokens,
    });
    // Resource use (#1610): a key only where the server reports the value, never a zero.
    if let Some(bytes) = t.memory_bytes {
        v["memory_bytes"] = json!(bytes);
        if let Some(kind) = t.memory_kind {
            v["memory_kind"] = json!(kind);
        }
    }
    if let Some(cpu) = t.cpu_percent {
        v["cpu_percent"] = json!(cpu);
    }
    v
}

/// The resource use of the terminals of one space (#1610): the sums of the values the server
/// reports, a key only when at least one terminal reports it. `memory_kind` only when all
/// reporting terminals measure the same thing.
pub(super) fn space_totals(terminals: &[poimen_client::protocol::Terminal]) -> Option<Value> {
    let memory: Vec<_> = terminals.iter().filter_map(|t| t.memory_bytes).collect();
    let cpu: Vec<_> = terminals.iter().filter_map(|t| t.cpu_percent).collect();
    let mut v = json!({});
    if !memory.is_empty() {
        v["memory_bytes"] = json!(memory.iter().sum::<u64>());
        let mut kinds = terminals
            .iter()
            .filter(|t| t.memory_bytes.is_some())
            .map(|t| t.memory_kind);
        if let Some(first @ Some(_)) = kinds.next()
            && kinds.all(|k| k == first)
        {
            v["memory_kind"] = json!(first);
        }
    }
    if !cpu.is_empty() {
        v["cpu_percent"] = json!(cpu.iter().sum::<u32>());
    }
    (!v.as_object().is_none_or(|o| o.is_empty())).then_some(v)
}

/// What `get_terminal` adds from `terminal.processes` and `terminal.resources` (#1610). A server
/// that predates a request, or fails it, leaves its keys out.
pub(super) fn with_resources(v: &mut Value, client: &poimen_client::Client, id: &str) {
    if let Ok(processes) = client.terminal_processes(id)
        && !processes.is_empty()
    {
        v["processes"] = json!(processes);
    }
    if let Ok(r) = client.terminal_resources(id) {
        if let Some(p) = r.memory_peak {
            v["memory_peak"] = json!(p);
        }
        if let Some(p) = r.cpu_peak {
            v["cpu_peak"] = json!(p);
        }
    }
}

/// `get_terminal` (#1153): the compact view plus the source of the agent status, its times, the
/// child records and the status history.
pub(super) fn terminal_detail(t: &poimen_client::protocol::Terminal) -> Value {
    let mut v = terminal_json(t);
    if let Some(a) = &t.agent {
        v["agent"] = json!({
            "kind": a.agent,
            "status": a.status,
            "source": t.agent_source,
            "message": a.message,
            "message_at": a.message_at,
            "status_since": a.status_since,
            "reported_at": a.reported_at,
            "silent_since": a.silent_since,
            "title": a.title,
            "progress": a.progress,
            "block_kind": a.kind,
            "tone": a.tone,
            "session_id": a.session_id,
        });
    }
    v["hibernated"] = json!(t.hibernated);
    v["records"] = json!(t.records);
    v["status_changes"] = json!(t.status_history);
    v
}
