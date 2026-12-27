//! Wire types of what an agent writes through `poimen mcp` and `run_session` (ADR 0012, #615) and
//! the placement of a terminal's tab (ADR 0010, #744).

use serde::{Deserialize, Serialize};

/// What an agent writes through `poimen mcp` (ADR 0012, #615, #1181, #1183, #1184).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentWriteAction {
    /// Starts an agent in a terminal of the space.
    StartAgent,
    /// Types a prompt into the agent of a terminal.
    PromptAgent,
    /// Runs a command in a new shell pane.
    StartShell,
    /// Interrupts or closes a terminal.
    StopTerminal,
    /// Types into an existing terminal.
    WriteTerminal,
    /// Makes a space for a directory (#1209).
    CreateSpace,
}

impl AgentWriteAction {
    /// Whether a scoped grant can cover the write (ADR 0041): `write_terminal` and
    /// `create_space` ask per call.
    #[must_use]
    pub fn grantable(self) -> bool {
        !matches!(self, Self::WriteTerminal | Self::CreateSpace)
    }
}

/// Params of `agent.confirm` (#615): an agent (the terminal `caller_terminal_id`) wants to write
/// into `space_id`, which is not its own space. The server asks the connected app and answers
/// when the user did, or after `wait_ms` (default and cap [`CONFIRM_WAIT_MS`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentConfirm {
    pub caller_terminal_id: String,
    pub action: AgentWriteAction,
    /// The space written into; the server resolves its name.
    pub space_id: String,
    /// The terminal prompted; absent for a start in a new terminal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_id: Option<String>,
    /// What the write does, shown to the user as is: the prompt or the command line; for
    /// `start_shell` also the directory and the environment the call sets.
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_ms: Option<u64>,
}

/// How long `agent.confirm` waits for the user at most.
pub const CONFIRM_WAIT_MS: u64 = 60_000;

/// Why `agent.confirm` answered as it did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfirmReason {
    Approved,
    Declined,
    /// The user did not answer in time.
    Timeout,
    /// No app is subscribed, so nobody can be asked.
    NoApp,
}

/// Result of `agent.confirm`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmResult {
    pub approved: bool,
    pub reason: ConfirmReason,
}

/// Params of `agent.confirm_answer`: the app's answer to an [`crate::Event::AgentConfirmRequested`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentConfirmAnswer {
    pub id: String,
    pub approve: bool,
}

/// Params of `agent.write_notice` (#615): an agent wrote through `poimen mcp`; the server tells
/// the apps ([`crate::Event::AgentWrote`]) so the notification center lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentWriteNotice {
    pub caller_terminal_id: String,
    pub action: AgentWriteAction,
    pub space_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_id: Option<String>,
    pub text: String,
    /// The user approved it in the app; false for a write in the caller's own space.
    #[serde(default)]
    pub confirmed: bool,
    /// A `start_agent` on a new worktree that the rule allowed without a question (ADR 0026):
    /// the directory of the repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    /// What allowed the write, for the server's `agents.log`; absent from an older console.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_by: Option<WriteAllowance>,
}

/// What allowed an agent's write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum WriteAllowance {
    /// It went into the caller's own space.
    OwnSpace,
    /// It went into a terminal the caller had started itself, in another space.
    OwnTerminal,
    /// The user said yes in the app.
    Dialog,
    /// A grant covered it (ADR 0018).
    Grant { id: String },
    /// The user's setting for worktree starts (ADR 0026).
    WorktreeRule,
    /// The user's setting for starts in other spaces (ADR 0034).
    CrossSpaceSetting,
    /// A reason this version does not know.
    #[serde(other)]
    Unknown,
}

/// The place of a terminal's tab in the app (ADR 0010).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    /// An editor tab.
    Editor,
    /// The terminal panel at the bottom.
    Panel,
}
