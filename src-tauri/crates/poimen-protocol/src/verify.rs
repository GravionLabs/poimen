//! The verify of a report (`Terminal.verify`, `terminal.verify_changed`): the server runs the
//! project's `verify` command after an agent reported `succeeded`, and on the request
//! `terminal.verify`.

use serde::{Deserialize, Serialize};

/// Where a verify stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerifyStatus {
    Running,
    Passed,
    Failed,
    TimedOut,
    /// The failure goes back to the agent, whose next report on the dispatch is awaited.
    Returned,
}

/// The check of the work a terminal reported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verify {
    pub status: VerifyStatus,
    pub command: String,
    /// Absent while it runs, after a timeout and when the command never ran to an exit code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<u32>,
    /// The last lines of the screen at the end; the error when it could not be started.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tail: Vec<String>,
    /// The id of the verify terminal; absent until it has started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<String>,
    /// Milliseconds since the epoch.
    pub started_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<u64>,
    /// How long it may run.
    pub timeout_ms: u64,
    /// The dispatch of the report it checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispatch: Option<String>,
    /// The project has `verifyPolicy: "return"`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub send_back: bool,
    /// How often a failure went back to the agent.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub returns: u32,
    /// When the line of the current return was typed into the agent, in milliseconds since the
    /// epoch; absent until then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_sent_at: Option<u64>,
    /// It was asked for, not started by a report: its terminal stays when it passes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_demand: bool,
}

/// Params of `terminal.verify`: run the verify of the project of this terminal now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalVerify {
    pub terminal_id: String,
}

/// Whether `terminal.verify` started the verify, or why nothing runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerifyStart {
    Started,
    /// The project has no `verify` for this platform.
    None,
    /// The project file is not trusted.
    Untrusted,
    /// A sandboxed process could write the worktree.
    Sandboxed,
    /// A verify of the terminal is pending.
    Running,
}

/// Result of `terminal.verify`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifyStarted {
    pub state: VerifyStart,
    /// The id of the verify terminal; only with `started`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<String>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Verify {
    /// Whether the result is still open.
    pub fn pending(&self) -> bool {
        matches!(self.status, VerifyStatus::Running | VerifyStatus::Returned)
    }
}
