//! The records of the worktrees of workers (#1556) and what their agents report; the sweeper
//! of the parent module decides what happens to them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use poimen_protocol::{AgentStatus, Event};
use serde::{Deserialize, Serialize};

use crate::{lock, now_millis};

const FILE: &str = "worker-worktrees.json";

/// A terminal `start_agent` started in the worktree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Worker {
    pub(super) terminal: String,
    /// Its agent reported a status at least once.
    #[serde(default)]
    pub(super) reported: bool,
    /// Since when its agent is `done`; it stays set when the agent or the terminal ends after.
    #[serde(default)]
    pub(super) done_since: Option<u64>,
}

/// A worktree poimen created for a worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Record {
    /// Also in the marker file of the worktree.
    pub(super) id: String,
    pub(super) path: String,
    #[serde(default)]
    pub(super) branch: Option<String>,
    /// The commit it was created at.
    pub(super) start: String,
    /// The last commit seen on `origin/<branch>`.
    #[serde(default)]
    pub(super) pushed: Option<String>,
    /// The spaces `start_agent` made on it (`new_space`).
    #[serde(default)]
    pub(super) spaces: Vec<String>,
    /// In the order they were started.
    pub(super) workers: Vec<Worker>,
    /// The user opened a terminal in it: it is theirs now and is never removed.
    #[serde(default)]
    pub(super) user_opened: bool,
    /// The project's teardown ran after the last work.
    #[serde(default)]
    pub(super) torn_down: bool,
    /// Why the teardown failed; it is not run again before a worker works again.
    #[serde(default)]
    pub(super) teardown_failed: Option<String>,
}

#[derive(Default)]
pub(super) struct State {
    pub(super) records: Vec<Record>,
    /// When `origin` was last asked about a record, and what came of it.
    pub(super) asked: HashMap<String, (u64, Result<(), String>)>,
}

/// The records, kept in `worker-worktrees.json` beside `server.json`.
pub(crate) struct Finished {
    pub(super) file: PathBuf,
    /// Locked after `inner`. Every agent status waits for it with `inner` held, and so does the
    /// input to every terminal: no process runs while it is held.
    pub(super) state: Mutex<State>,
    /// One start of a worker at a time, held while git runs; locked before `state`.
    pub(super) starting: Mutex<()>,
    /// One sweep at a time.
    pub(super) sweeping: Mutex<()>,
}

/// Whether input is something a person or an agent typed, not what a terminal sends by itself
/// (focus and mouse reports, answers to queries).
pub(crate) fn is_typed(data: &str) -> bool {
    !data.starts_with('\u{1b}') || data.starts_with("\u{1b}[200~")
}

impl Finished {
    pub(crate) fn load(state_file: &Path) -> Self {
        let file = state_file.with_file_name(FILE);
        // A file that cannot be read means nothing is known, so nothing is removed.
        let records = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            file,
            state: Mutex::new(State {
                records,
                ..State::default()
            }),
            starting: Mutex::new(()),
            sweeping: Mutex::new(()),
        }
    }

    pub(super) fn save(&self, state: &State) -> std::io::Result<()> {
        let text = serde_json::to_vec_pretty(&state.records).map_err(std::io::Error::other)?;
        let tmp = self.file.with_extension("json.tmp");
        let _writing = crate::sealed::writing(&self.file)?;
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &self.file)
    }

    /// Follows the status of the workers' agents. Called for every event the server publishes.
    pub(crate) fn observe(&self, event: &Event) {
        let Event::AgentStatusChanged {
            terminal_id,
            status,
            ..
        } = event
        else {
            return;
        };
        let mut state = lock(&self.state);
        if note_status(&mut state, terminal_id, *status, now_millis()) {
            // The next write has it too, should this one fail.
            let _ = self.save(&state);
        }
    }
}

/// Notes the status of a worker's agent; `true` when a record changed.
pub(super) fn note_status(
    state: &mut State,
    terminal_id: &str,
    status: AgentStatus,
    now_ms: u64,
) -> bool {
    let mut changed = false;
    for record in &mut state.records {
        let Some(worker) = record
            .workers
            .iter_mut()
            .find(|w| w.terminal == terminal_id)
        else {
            continue;
        };
        let before = worker.clone();
        match status {
            AgentStatus::Done => {
                worker.reported = true;
                worker.done_since.get_or_insert(now_ms);
            }
            AgentStatus::Idle
            | AgentStatus::Working
            | AgentStatus::Blocked
            | AgentStatus::Error => {
                worker.reported = true;
                worker.done_since = None;
            }
            // The agent ended: what it was last counts.
            AgentStatus::Gone => {}
        }
        if *worker == before {
            continue;
        }
        changed = true;
        // New work: everything is checked again.
        if worker.done_since.is_none() {
            record.torn_down = false;
            record.teardown_failed = None;
        }
        state.asked.remove(&record.id);
    }
    changed
}

#[cfg(test)]
#[path = "finished_tests.rs"]
mod tests;
