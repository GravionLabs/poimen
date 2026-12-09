//! `terminal.report_done` (#980), `terminal.dispatch` (#1347) and `terminal.report_read` (#1574).

use serde::{Deserialize, Serialize};

/// The result an agent reported at its end (`terminal.report_done`, #980).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentReport {
    /// `succeeded`, `failed` or `cancelled`.
    pub outcome: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// When it was reported, milliseconds since the epoch.
    pub at: u64,
    /// The server typed the line about it into the starting agent (or there is none to tell).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub notified: bool,
    /// The assignment it reports on (#1347); absent for a terminal that never got a dispatch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispatch: Option<String>,
}

/// Params of `terminal.report_done`: the agent of the terminal reports its result; the answer is
/// the stored [`AgentReport`]. `outcome` is `succeeded`, `failed` or `cancelled`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalReportDone {
    pub terminal_id: String,
    pub outcome: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// The dispatch of the prompt it answers (#1347); a report with another one than the
    /// terminal's latest is refused. Optional for one release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispatch: Option<String>,
}

/// Params of `terminal.dispatch` (#1347): a new assignment of the terminal. The id becomes the
/// terminal's latest (`Terminal.dispatch`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalDispatch {
    pub terminal_id: String,
}

/// The answer of `terminal.dispatch`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DispatchResult {
    pub dispatch: String,
}

/// Params of `terminal.report_read` (#1574): the starter has read the terminal's report, so its
/// line is never typed. `dispatch` names the assignment that was read (default: the latest); a
/// report on another one is left alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalReportRead {
    pub terminal_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispatch: Option<String>,
}

/// The worker of a `deliver.worker` run row (#1738): the optional `worker` field of `RunEvent` in
/// `Run.events`, as `recordWorker` of the deliver skill writes it. Additive: an older client
/// ignores it, a row without it is unchanged, so the protocol version stays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worker {
    pub name: String,
    pub role: String,
    pub handle: String,
    /// The agent session id, once the skill knows it (skills#1527).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

/// The agent session of a worker (`deliver.session`, #1696, skills#1527): the optional
/// `workerSession` field of a `RunEvent` in `Run.events`. `handle` is the one of its `Worker`.
/// Additive like `Worker`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerSession {
    pub handle: String,
    /// `claude` or `copilot`.
    pub harness: String,
    pub id: String,
    /// The directory the worker runs in; empty when not sent.
    #[serde(default)]
    pub cwd: String,
}
