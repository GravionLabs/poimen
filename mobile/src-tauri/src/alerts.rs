//! The local notifications of the phone (ADR 0037, no push): an agent that turned `blocked` or
//! `done` since the phone last knew it. The core feeds every list and status event of a machine;
//! a status is announced when it differs from the last one known for the terminal, so a reconnect
//! announces what changed while the phone was away. The first terminal list of a machine in a run
//! only sets what is known: starting the app announces nothing.
//!
//! A notification names the agent, its terminal, space and machine, never a message or a
//! question of the agent: it may show on the lock screen (owner decision 2026-12-19).

use std::collections::HashMap;

use serde_json::Value;

use crate::machine_conn::Data;

/// A notification to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    /// The same for every notification of one terminal, so a new one replaces the last.
    pub id: i32,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Default)]
struct TerminalSeen {
    name: String,
    space_id: String,
    status: Option<String>,
}

#[derive(Debug, Default)]
struct MachineSeen {
    /// Whether a terminal list of this run arrived: the first one announces nothing.
    listed: bool,
    spaces: HashMap<String, String>,
    terminals: HashMap<String, TerminalSeen>,
}

/// What the phone knows of the agents of every machine, to announce a transition once.
#[derive(Debug, Default)]
pub struct Watch {
    machines: HashMap<String, MachineSeen>,
}

/// Whether `status` is announced.
fn announced(status: &str) -> bool {
    matches!(status, "blocked" | "done")
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

impl Watch {
    /// Forgets `machine_id`: its next terminal list is a first one again and announces nothing.
    pub fn forget(&mut self, machine_id: &str) {
        self.machines.remove(machine_id);
    }

    /// Takes one list or event of `machine_id` (named `machine_name`); the notifications it
    /// makes due.
    pub fn observe(&mut self, machine_id: &str, machine_name: &str, data: &Data) -> Vec<Alert> {
        let seen = self.machines.entry(machine_id.to_owned()).or_default();
        match data {
            Data::Answer { method, result } if method == "space.list" => {
                seen.spaces = result["spaces"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|s| (text(&s["id"]), text(&s["name"])))
                    .collect();
                Vec::new()
            }
            Data::Answer { method, result } if method == "terminal.list" => {
                let first = !seen.listed;
                seen.listed = true;
                let mut known = std::mem::take(&mut seen.terminals);
                let mut alerts = Vec::new();
                for terminal in result["terminals"].as_array().into_iter().flatten() {
                    let id = text(&terminal["id"]);
                    let status = terminal["agent"]["status"].as_str().map(str::to_owned);
                    let before = known.remove(&id).and_then(|t| t.status);
                    let now = TerminalSeen {
                        name: text(&terminal["name"]),
                        space_id: text(&terminal["space_id"]),
                        status,
                    };
                    if !first
                        && let Some(status) = &now.status
                        && announced(status)
                        && before.as_ref() != Some(status)
                    {
                        let agent = terminal["agent"]["agent"].as_str();
                        alerts.push(alert(machine_id, machine_name, seen, &id, &now, agent));
                    }
                    seen.terminals.insert(id, now);
                }
                alerts
            }
            Data::Answer { .. } => Vec::new(),
            Data::Event { event, data } if event == "agent.status_changed" => {
                let id = text(&data["terminal_id"]);
                let status = text(&data["status"]);
                let terminal = seen.terminals.entry(id.clone()).or_default();
                if status == "gone" {
                    terminal.status = None;
                    return Vec::new();
                }
                let before = terminal.status.replace(status.clone());
                if !announced(&status) || before.as_deref() == Some(status.as_str()) {
                    return Vec::new();
                }
                let terminal = &seen.terminals[&id];
                vec![alert(
                    machine_id,
                    machine_name,
                    seen,
                    &id,
                    terminal,
                    data["agent"].as_str(),
                )]
            }
            Data::Event { .. } => Vec::new(),
        }
    }
}

/// The notification of `terminal`, whose status is `blocked` or `done`.
fn alert(
    machine_id: &str,
    machine_name: &str,
    seen: &MachineSeen,
    terminal_id: &str,
    terminal: &TerminalSeen,
    agent: Option<&str>,
) -> Alert {
    let agent = agent.filter(|a| !a.is_empty()).unwrap_or("An agent");
    let title = match terminal.status.as_deref() {
        Some("blocked") => format!("{agent} waits"),
        _ => format!("{agent} is done"),
    };
    let space = seen.spaces.get(&terminal.space_id).map(String::as_str);
    let body = [Some(terminal.name.as_str()), space, Some(machine_name)]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    Alert {
        id: alert_id(machine_id, terminal_id),
        title,
        body,
    }
}

/// A notification id of a terminal that stays the same across runs (FNV-1a), positive as both
/// platforms want it.
fn alert_id(machine_id: &str, terminal_id: &str) -> i32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in machine_id.bytes().chain([0]).chain(terminal_id.bytes()) {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    i32::try_from(hash & 0x7fff_ffff).unwrap_or(1).max(1)
}

#[cfg(test)]
#[path = "alerts_tests.rs"]
mod tests;
