//! The terminal backend poimen talks to, and starting it when it is not running (ADR 0003).
//!
//! poimen never owns pane state and stops the server only on a confirmed restart or quit: `ensure_running` only starts a missing
//! server, detached from poimen, and waits until it answers. A server that already answers (also
//! one started by another client) is left alone. `PoimenBackend` is the only implementation; the
//! traits of this module are the seam the tests use (`backend_fake.rs`).

use std::fmt;

use serde::Serialize;
use serde_json::Value;

pub use crate::agent_session::{AgentSession, PromptOutcome};

/// What `ensure_running` found or did.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A server already answered; nothing was started.
    AlreadyRunning,
    /// Nothing answered and `autoStart` is off.
    Disabled,
    /// poimen started the server and it answers.
    Started,
    /// A server answers but is older than the one poimen bundles. Left running: stopping it ends
    /// every terminal, so it needs the user's consent (`ServerBackend::restart_server`).
    Outdated { running: String, bundled: String },
    /// A server answers with another protocol version. No second server is started on its socket.
    Incompatible { running: String, protocol: u32 },
}

#[derive(Debug, PartialEq, Eq)]
pub enum StartError {
    /// The start failed; the text is the whole message.
    Other(String),
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StartError::Other(message) => write!(f, "{message}"),
        }
    }
}

pub use poimen_core::layout::SplitDirection;

/// The account an agent starts with (#1351): the harness id and the name of one of its
/// `accounts` in the user settings of the terminal's server.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct AccountChoice {
    pub agent: String,
    pub name: String,
}

/// How a terminal stream is attached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Read-only; any number of observers per terminal.
    Observe,
    /// Writable; one controller per terminal.
    Control,
}

/// Version and protocol of the running backend, from the `ping` reply.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct BackendInfo {
    pub version: String,
    /// `None` when the server reports a version but no protocol: shown, but not checked.
    pub protocol: Option<u32>,
    /// The protocol poimen supports, so the frontend can flag a mismatch.
    pub supported: u32,
}

/// Spaces, tabs and terminals in one read, in the backend-neutral shape (#586); the wire shape of
/// the `snapshot` command.
pub use poimen_core::snapshot::Snapshot;

/// A space whose layout the backend resolves and builds itself (poimen-server's `space.create`).
#[derive(Debug, Clone, Copy)]
pub struct LayoutRequest<'a> {
    pub cwd: &'a str,
    pub label: &'a str,
    /// The user's answer to an earlier [`LaidOut::Trust`]; `None` on the first send.
    pub decision: Option<&'a crate::trust::Decision>,
    /// Replaces the command of the layout's root pane (a task's command).
    pub command: Option<&'a str>,
    /// Extra environment of the new terminals (a task's `POIMEN_ISSUE` and `POIMEN_BRANCH`).
    pub env: Option<&'a std::collections::BTreeMap<String, String>>,
    /// The issue the new space is linked to (a task start, #1478).
    pub issue: Option<&'a poimen_client::protocol::SpaceIssue>,
    /// The lane the new space starts in (a task start, #1605); an older server ignores it.
    pub status: Option<&'a str>,
    /// The repositories of a multi-repo task (#1907); empty for any other space.
    pub repos: &'a [poimen_client::protocol::SpaceRepo],
}

/// A layout the backend builds into an existing space itself (poimen-server's
/// `space.apply_layout`): the resolved layout of the space (rebuild) or a preset of its project
/// file, as new tabs.
#[derive(Debug, Clone, Copy)]
pub struct ApplyRequest<'a> {
    pub space_id: &'a str,
    /// The directory whose project file and layout count (the space's own for a rebuild).
    pub cwd: &'a str,
    /// A preset of the project file; `None`: the resolved layout with the project's `setup`.
    pub preset: Option<&'a str>,
    /// The user's answer to an earlier [`LaidOut::Trust`]; `None` on the first send.
    pub decision: Option<&'a crate::trust::Decision>,
}

/// What [`SpaceBackend::create_space_with_layout`] and [`SpaceBackend::apply_layout`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaidOut {
    /// The space exists with its layout (and the setup tab, when `setup_started`); for
    /// `apply_layout` the space it was built into.
    Created {
        space_id: String,
        warnings: Vec<String>,
        setup_started: bool,
    },
    /// The project file has untrusted commands; nothing was created.
    Trust(crate::trust::TrustRequest),
}

/// An event pushed by the backend (`kind` and a payload), or one of the synthetic
/// `poimen.connected`, `poimen.disconnected` and `poimen.resync`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BackendEvent {
    pub kind: String,
    pub data: Value,
}

/// The kind of the event that carries an agent status change of one terminal to the frontend,
/// with `{terminal_id, agent_status, agent_message?, agent_message_at?}` (poimen-server's
/// `agent.status_changed` is mapped onto it).
pub const AGENT_STATUS_CHANGED: &str = "terminal.agent_status_changed";

/// Why a stream ended, when the reason is more than text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseCode {
    /// Another client holds the controller; the stream can be reopened as an observer or with a
    /// takeover.
    ControllerHeld,
    /// The terminal's process ended (`exit_code` says how); the last screen stays.
    Exited,
    /// The connection to the server ended without a record (it stopped or crashed); the
    /// terminal may live on in its host, so the view attaches again once a server answers.
    Lost,
}

/// One record of a terminal stream. `bytes` is base64.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamRecord {
    /// The screen is replaced: a full redraw at the given size.
    Reset { cols: u16, rows: u16, bytes: String },
    /// More output to write to the screen.
    Output { bytes: String },
    /// The size of the stream changed.
    Resized { cols: u16, rows: u16 },
    /// This client holds (or no longer holds) the controller of the terminal.
    Controller { attached: bool },
    /// The last record of every stream.
    Closed {
        reason: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        exit_code: Option<i32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        code: Option<CloseCode>,
    },
}

/// What `open_stream` needs.
#[derive(Debug, Clone, Copy)]
pub struct StreamRequest<'a> {
    pub mode: Mode,
    pub target: &'a str,
    pub takeover: bool,
}

/// An opened stream. It carries raw PTY bytes: xterm.js tracks the terminal modes itself, so the
/// mouse and the wheel reach the application as escape sequences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct OpenedStream {
    pub id: u32,
}

/// Receives the records of a stream, from a reader thread, with the stream id.
pub type OnRecord = Box<dyn Fn(u32, StreamRecord) + Send + 'static>;

/// The server behind a backend: its start and stop, its version and its client.
pub trait ServerBackend: Send + Sync {
    /// `agents.claude.classicRenderer`: while on, terminals created afterwards get
    /// `CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN=1`. Running terminals keep their environment.
    fn set_claude_classic_renderer(&self, on: bool);

    /// Makes sure the backend answers: returns at once when it does, otherwise starts it (when
    /// `auto_start` allows) and waits. Never stops or restarts a running backend.
    fn ensure_running(&self, auto_start: bool) -> Result<Outcome, StartError>;

    /// Stops the running server and starts the bundled one. Ends every terminal: only after the
    /// user confirmed.
    fn restart_server(&self) -> Result<Outcome, StartError>;

    /// Restarts an outdated local server without a confirmation when the restart loses nothing
    /// (#1293, `poimen_server::auto_restart`); otherwise stops nothing and says why. `Err` is a
    /// restart that ran and failed.
    fn auto_restart_server(&self) -> Result<crate::poimen_server::auto_restart::Auto, StartError>;

    /// Stops the running server (the confirmed "Quit poimen and stop server"). Ends every terminal.
    fn stop_server(&self) -> Result<(), StartError>;

    /// Version and protocol; `None` when unreachable or too old to say.
    fn info(&self) -> Option<BackendInfo>;

    /// The client of the poimen-server behind this backend; `None` without one (the fake of the
    /// tests). The requests without a method of their own go through it.
    fn agent_client(&self) -> Option<&poimen_client::Client>;
}

/// Spaces, their layouts and their tabs.
pub trait SpaceBackend: Send + Sync {
    /// Lists spaces, tabs and terminals.
    fn snapshot(&self) -> Result<Snapshot, String>;

    /// Creates a space with the layout the backend resolves and builds itself, asking for trust
    /// in the project file first; `None` when the backend does not build layouts (the fake of the
    /// tests without an answer set).
    fn create_space_with_layout(
        &self,
        request: LayoutRequest<'_>,
    ) -> Option<Result<LaidOut, String>>;

    /// Builds a layout into an existing space as new tabs, asking for trust in the project file
    /// first; `None` when the backend does not build layouts (the fake of the tests without an
    /// answer set).
    fn apply_layout(&self, request: ApplyRequest<'_>) -> Option<Result<LaidOut, String>>;

    fn focus_space(&self, space_id: &str) -> Result<(), String>;

    fn close_space(&self, space_id: &str) -> Result<(), String>;

    /// Renames a space; the label must not be blank.
    fn rename_space(&self, space_id: &str, label: &str) -> Result<(), String>;

    /// `space.set_status` (ADR 0028): the board lane and rank of a space, before the space
    /// `before` of the same server (the end of the lane without it). A server that does not know
    /// the request answers `unknown_method`.
    fn set_space_status(
        &self,
        space_id: &str,
        status: &str,
        before: Option<&str>,
    ) -> Result<(), String>;

    /// Closes a tab with all its terminals.
    fn close_tab(&self, tab_id: &str) -> Result<(), String>;

    /// Renames a tab; the name must not be blank.
    fn rename_tab(&self, tab_id: &str, name: &str) -> Result<(), String>;

    /// Sets the ratio (share of the first child) of a split of a tab.
    fn resize_split(&self, tab_id: &str, split_id: &str, ratio: f64) -> Result<(), String>;

    /// Focuses a terminal of a tab for every client.
    fn focus_tab(&self, tab_id: &str, terminal_id: &str) -> Result<(), String>;
}

/// Terminals: create, split, close, name, type into and read.
pub trait TerminalBackend: Send + Sync {
    /// `terminal.processes` (#1608): the processes of a terminal's tree, read now. A server that
    /// does not know the request answers `unknown_method`.
    fn terminal_processes(
        &self,
        terminal_id: &str,
    ) -> Result<Vec<poimen_client::protocol::TerminalProcess>, String>;

    /// `terminal.resources` (#1609): the short history and last peaks of a terminal's memory and
    /// CPU load. A server that does not know the request answers `unknown_method`.
    fn terminal_resources(
        &self,
        terminal_id: &str,
    ) -> Result<poimen_client::protocol::TerminalResourcesResult, String>;

    /// A new terminal in a space (a new tab); returns its id.
    fn create_terminal(&self, space_id: &str, cwd: Option<&str>) -> Result<Option<String>, String>;

    /// A new terminal in a space that runs `argv` (a program and its arguments, never through a
    /// shell) in `cwd`, named `name`, for the terminal panel (ADR 0010, ADR 0019); returns its id.
    fn create_program_terminal(
        &self,
        space_id: &str,
        cwd: &str,
        name: &str,
        argv: &[String],
    ) -> Result<Option<String>, String> {
        self.create_program_terminal_env(space_id, cwd, name, argv, Default::default())
    }

    /// Like [`create_program_terminal`](Self::create_program_terminal) with extra environment.
    fn create_program_terminal_env(
        &self,
        space_id: &str,
        cwd: &str,
        name: &str,
        argv: &[String],
        env: std::collections::BTreeMap<String, String>,
    ) -> Result<Option<String>, String>;

    /// A split is a new terminal next to `target`; `ratio` is the share the target keeps.
    fn split(
        &self,
        target: &str,
        direction: SplitDirection,
        cwd: Option<&str>,
        ratio: Option<f64>,
    ) -> Result<Option<String>, String>;

    fn close_terminal(&self, terminal_id: &str) -> Result<(), String>;

    /// Replaces a terminal by a new one with the same directory, program and place in its tab
    /// (a terminal on an older PTY host runs on the bundled one afterwards); the old process
    /// ends. Returns the new terminal's id.
    fn restart_terminal(&self, terminal_id: &str) -> Result<Option<String>, String>;

    /// A blank label clears the name.
    fn rename_terminal(&self, terminal_id: &str, label: Option<&str>) -> Result<(), String>;

    /// Types `text` into the terminal and presses Enter.
    fn send_input(&self, terminal_id: &str, text: &str) -> Result<(), String>;

    /// Types `text` into the terminal as is, without Enter.
    fn send_text(&self, terminal_id: &str, text: &str) -> Result<(), String>;

    /// Whether the prompt bar of the terminal holds unsent text; the server keeps its agent awake
    /// meanwhile (#1163).
    fn terminal_draft(&self, terminal_id: &str, draft: bool) -> Result<(), String>;
}

/// The agents in the terminals, their sessions and their grants.
pub trait AgentBackend: Send + Sync {
    /// Acknowledges the status of the agent in a terminal (the agent board's "seen", #1369).
    fn mark_seen(&self, terminal_id: &str) -> Result<(), String>;

    /// Starts the agent `kind` in the terminal; with `account` the harness's account directory
    /// is set for the agent (ADR 0031, #1351). `under` is the `sandbox-run` line in front of the
    /// command, empty without a sandbox (ADR 0044).
    fn agent_start(
        &self,
        terminal_id: &str,
        kind: &str,
        name: Option<&str>,
        args: &[String],
        account: Option<&AccountChoice>,
        under: &str,
    ) -> Result<(), String>;

    fn agent_rename(&self, target: &str, name: Option<&str>) -> Result<(), String>;

    fn agent_prompt(&self, target: &str, text: &str) -> PromptOutcome;

    /// Selects `choice` of the open question `question_id` of an agent (`agent.answer`). The
    /// error of a server that predates the request is `space_status::UNKNOWN_METHOD` alone.
    fn agent_answer(
        &self,
        target: &str,
        question_id: &str,
        choice: &str,
    ) -> Result<poimen_client::protocol::AgentAnswerResult, String>;

    /// The user's answer to an agent's request to write into another space
    /// (`agent.confirm_requested`, #615).
    fn agent_confirm_answer(&self, id: &str, approve: bool) -> Result<(), String>;

    /// The user's answer to a lead agent's request for a scoped write grant
    /// (`agent.grant_requested`, ADR 0018, #1211): no, or yes with fewer spaces or a lower limit.
    fn agent_grant_answer(
        &self,
        answer: &poimen_client::protocol::AgentGrantAnswer,
    ) -> Result<(), String>;

    /// Revokes the grant `id`; running agents are left alone (ADR 0018).
    fn agent_grant_revoke(&self, id: &str) -> Result<(), String>;

    /// The active grants (`agent.grants`).
    fn agent_grants(&self) -> Result<poimen_client::protocol::AgentGrants, String>;

    /// The agent session of a terminal whose transcript poimen can read.
    fn agent_session(&self, terminal_id: &str) -> Result<Option<AgentSession>, String>;

    /// The updates the agent transcript of a terminal gained since the follower's last call,
    /// read where the transcript lives (`agent.transcript`, #698).
    fn agent_transcript(
        &self,
        request: &poimen_client::protocol::AgentTranscript,
    ) -> Result<poimen_client::protocol::AgentTranscriptResult, String>;
}

/// Live terminal streams and the events of the backend.
pub trait StreamBackend: Send + Sync {
    /// Opens a terminal stream; `on_record` gets its records and, last, a `Closed`.
    fn open_stream(
        &self,
        request: StreamRequest<'_>,
        on_record: OnRecord,
    ) -> Result<OpenedStream, String>;

    fn stream_input(&self, id: u32, text: &str) -> Result<(), String>;

    fn stream_resize(&self, id: u32, cols: u16, rows: u16) -> Result<(), String>;

    /// Ends one stream (releases a held controller); the terminal keeps running.
    fn close_stream(&self, id: u32);

    fn close_streams(&self);

    /// Subscribes to events and calls `emit` for each one, reconnecting when the connection is
    /// lost. Runs forever on the calling thread.
    fn watch(&self, emit: &dyn Fn(&BackendEvent));
}

/// A terminal backend: what the commands of poimen need from the server, one trait per topic.
/// `PoimenBackend` is the only implementation; the traits are the seam of the tests
/// (`backend_fake.rs`). A method without a default is one every implementation has to write; a
/// default only builds on other methods. A function that needs one topic takes that trait, and a
/// `dyn Backend` coerces to it. Errors are text for the user.
pub trait Backend:
    ServerBackend + SpaceBackend + TerminalBackend + AgentBackend + StreamBackend
{
}

impl<T> Backend for T where
    T: ServerBackend + SpaceBackend + TerminalBackend + AgentBackend + StreamBackend + ?Sized
{
}

/// The result sent to the frontend (command `ensure_backend`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendStatus {
    /// `running`, `started`, `disabled`, `outdated`, `incompatible` or `failed`.
    pub state: &'static str,
    /// Why the start failed; `None` otherwise.
    pub reason: Option<String>,
    /// The version of the running server (`outdated`, `incompatible`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub running: Option<String>,
    /// The version poimen bundles (`outdated`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bundled: Option<String>,
    /// The protocol version of the running server (`incompatible`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protocol: Option<u32>,
}

impl From<Result<Outcome, StartError>> for BackendStatus {
    fn from(result: Result<Outcome, StartError>) -> Self {
        let base = Self {
            state: "failed",
            reason: None,
            running: None,
            bundled: None,
            protocol: None,
        };
        match result {
            Ok(Outcome::AlreadyRunning) => Self {
                state: "running",
                ..base
            },
            Ok(Outcome::Started) => Self {
                state: "started",
                ..base
            },
            Ok(Outcome::Disabled) => Self {
                state: "disabled",
                ..base
            },
            Ok(Outcome::Outdated { running, bundled }) => Self {
                state: "outdated",
                running: Some(running),
                bundled: Some(bundled),
                ..base
            },
            Ok(Outcome::Incompatible { running, protocol }) => Self {
                state: "incompatible",
                running: Some(running),
                protocol: Some(protocol),
                ..base
            },
            Err(err) => Self {
                reason: Some(err.to_string()),
                ..base
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frontend_status_names_the_state_and_reason() {
        let ok: BackendStatus = Ok(Outcome::Started).into();
        assert_eq!((ok.state, ok.reason), ("started", None));
        let off: BackendStatus = Ok(Outcome::Disabled).into();
        assert_eq!(off.state, "disabled");
        let old: BackendStatus = Ok(Outcome::Outdated {
            running: "0.1.0".into(),
            bundled: "0.2.0".into(),
        })
        .into();
        assert_eq!(
            serde_json::to_value(old).unwrap(),
            serde_json::json!({"state": "outdated", "reason": null, "running": "0.1.0", "bundled": "0.2.0"})
        );
        let other: BackendStatus = Ok(Outcome::Incompatible {
            running: "0.1.0".into(),
            protocol: 2,
        })
        .into();
        assert_eq!((other.state, other.protocol), ("incompatible", Some(2)));
        let bad: BackendStatus = Err(StartError::Other("no luck".into())).into();
        assert_eq!(bad.state, "failed");
        assert_eq!(bad.reason.as_deref(), Some("no luck"));
        let json = serde_json::to_value(BackendStatus::from(Ok(Outcome::AlreadyRunning))).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"state": "running", "reason": null})
        );
    }
}
