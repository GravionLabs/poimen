//! The events of a subscription and the stream records of an attachment.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::*;

/// An event line: `{"event": "<name>", "data": {...}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", content = "data")]
pub enum Event {
    #[serde(rename = "space.created")]
    SpaceCreated { space: Space },
    #[serde(rename = "space.renamed")]
    SpaceRenamed { space: Space },
    #[serde(rename = "space.closed")]
    SpaceClosed { space_id: String },
    /// The order of the space's tabs or its `active_tab` changed.
    #[serde(rename = "space.changed")]
    SpaceChanged { space: Space },
    #[serde(rename = "tab.created")]
    TabCreated { tab: Tab },
    /// The tab after any change of its tree, name, place in the order or focus.
    #[serde(rename = "tab.changed")]
    TabChanged { tab: Tab },
    #[serde(rename = "tab.closed")]
    TabClosed { tab_id: String, space_id: String },
    #[serde(rename = "terminal.created")]
    TerminalCreated { terminal: Terminal },
    #[serde(rename = "terminal.renamed")]
    TerminalRenamed { terminal: Terminal },
    #[serde(rename = "terminal.closed")]
    TerminalClosed {
        terminal_id: String,
        space_id: String,
    },
    #[serde(rename = "terminal.exited")]
    TerminalExited {
        terminal_id: String,
        exit_code: Option<u32>,
    },
    /// Stream record of an attached connection: raw PTY bytes (base64).
    #[serde(rename = "terminal.output")]
    TerminalOutput {
        terminal_id: String,
        seq: u64,
        data: String,
    },
    /// Stream record of an attached connection: the controller changed the size.
    #[serde(rename = "terminal.resized")]
    TerminalResized {
        terminal_id: String,
        seq: u64,
        cols: u16,
        rows: u16,
    },
    /// Stream record: the server ended this attachment (the process did not exit).
    #[serde(rename = "terminal.detached")]
    TerminalDetached {
        terminal_id: String,
        reason: DetachReason,
    },
    /// A controller attached (subscribers).
    #[serde(rename = "terminal.controller_attached")]
    TerminalControllerAttached { terminal_id: String },
    /// The controller detached or was dropped (subscribers).
    #[serde(rename = "terminal.controller_detached")]
    TerminalControllerDetached { terminal_id: String },
    /// The tokens of a terminal changed (reported, cleared or expired); carries all of them.
    #[serde(rename = "terminal.tokens_changed")]
    TerminalTokensChanged {
        terminal_id: String,
        tokens: BTreeMap<String, String>,
    },
    /// A subscribed client connected or went away (subscribers, except the one that joined);
    /// carries the kinds now connected, sorted.
    #[serde(rename = "server.clients_changed")]
    ServerClientsChanged { clients: Vec<ClientKind> },
    /// The server started or stopped holding a sleep inhibitor (`agents.keepAwake`, #987).
    #[serde(rename = "server.awake_changed")]
    ServerAwakeChanged { awake: bool },
    /// A limit reading or the error of an account (ADR 0033, #1509), or the pause of a terminal
    /// (#1511) changed: read `limits.get` and the terminals again. Only to subscriptions that declared a client.
    #[serde(rename = "limits.changed")]
    LimitsChanged {},
    /// Progress events of a run (agent-events, jsonl-file binding) in the repository at `root`,
    /// from `<run>.jsonl` of the shared event directory and `<git-common-dir>/.agents/events`:
    /// complete lines, JSON objects, unchanged, each `seq` once. Only with `run_events`.
    #[serde(rename = "run.events")]
    RunEvents {
        root: String,
        run: String,
        events: Vec<Value>,
    },
    /// An agent asks to write into another space (#615); only to subscriptions of kind `app`.
    /// Answered by `agent.confirm_answer`; gone with [`Event::AgentConfirmResolved`].
    #[serde(rename = "agent.confirm_requested")]
    AgentConfirmRequested {
        id: String,
        caller_terminal_id: String,
        caller_name: String,
        action: AgentWriteAction,
        space_id: String,
        space_name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        terminal_id: Option<String>,
        text: String,
        /// How long the request stays open.
        wait_ms: u64,
    },
    /// The confirmation `id` is settled (answered, timed out or abandoned).
    #[serde(rename = "agent.confirm_resolved")]
    AgentConfirmResolved { id: String },
    /// A lead asks for a write grant (ADR 0018); only to `app`, answered by `agent.grant_answer`.
    #[serde(rename = "agent.grant_requested")]
    AgentGrantRequested {
        id: String,
        lead_terminal_id: String,
        lead_name: String,
        plan: String,
        spaces: Vec<GrantSpace>,
        tools: Vec<AgentWriteAction>,
        max_agents: u32,
        #[serde(default)]
        worktrees: bool,
        /// How long the grant lasts once confirmed.
        duration_s: u64,
        /// How long the request stays open.
        wait_ms: u64,
    },
    /// The grant request `id` is settled (answered, timed out or abandoned).
    #[serde(rename = "agent.grant_resolved")]
    AgentGrantResolved { id: String },
    /// The first worktree start of an agent asks once (ADR 0026); only to `app`, answered by
    /// `agent.worktree_rule_answer`.
    #[serde(rename = "agent.worktree_rule_requested")]
    AgentWorktreeRuleRequested {
        id: String,
        caller_terminal_id: String,
        caller_name: String,
        space_name: String,
        /// The directory of the repository the start targets.
        repository: String,
        text: String,
        limit: u32,
        /// How long the request stays open.
        wait_ms: u64,
    },
    /// The question `id` is settled (answered, timed out or abandoned).
    #[serde(rename = "agent.worktree_rule_resolved")]
    AgentWorktreeRuleResolved { id: String },
    /// The active grants changed (given, revoked, expired, lead gone); all of them, only to `app`.
    #[serde(rename = "agent.grants_changed")]
    AgentGrantsChanged { grants: Vec<GrantInfo> },
    /// An agent wrote through `poimen mcp` (#615); only to subscriptions of kind `app`.
    #[serde(rename = "agent.wrote")]
    AgentWrote {
        caller_terminal_id: String,
        caller_name: String,
        action: AgentWriteAction,
        space_id: String,
        space_name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        terminal_id: Option<String>,
        text: String,
        confirmed: bool,
        /// The repository of a worktree start the rule allowed (ADR 0026).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        repository: Option<String>,
    },
    #[serde(rename = "agent.status_changed")]
    AgentStatusChanged {
        terminal_id: String,
        status: AgentStatus,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message_at: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        progress: Option<u8>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tone: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        /// Set while the server marks the agent silent (#898).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        silent_since: Option<u64>,
    },
    /// The child records of a terminal changed (#684); `records` is the whole list.
    #[serde(rename = "terminal.records_changed")]
    TerminalRecordsChanged {
        terminal_id: String,
        records: Vec<ChildRecord>,
    },
    /// A terminal's agent was hibernated, or the hibernation ended (`hibernated` absent), #903.
    #[serde(rename = "terminal.hibernated_changed")]
    TerminalHibernatedChanged {
        terminal_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hibernated: Option<Hibernated>,
    },
    /// The sandbox profile of a terminal changed (`terminal.report_sandbox`, ADR 0044).
    #[serde(rename = "terminal.sandbox_changed")]
    TerminalSandboxChanged {
        terminal_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profile: Option<String>,
    },
    /// Resuming a hibernated agent failed (#904): the hibernation ended and the shell stays.
    #[serde(rename = "terminal.resume_failed")]
    TerminalResumeFailed { terminal_id: String, reason: String },
    /// A file of `.agents/scripts/` of the repository `root` changed (#1097), after a `scripts.list`.
    #[serde(rename = "scripts.changed")]
    ScriptsChanged { root: String },
    /// A local gh-aw run collected a safe output (#1889, protocol 19); nothing went to GitHub.
    #[serde(rename = "scripts.safe_output_added")]
    SafeOutputAdded {
        run: String,
        item: crate::SafeOutputItem,
    },
    /// A due time of the script schedule of a remote machine (#1359, protocol 15), sent to the
    /// apps: one of them takes it with `schedule.claim` and starts the run on the machine.
    /// Sent again while it stays pending, to an app that subscribed since and every minute.
    #[serde(rename = "schedule.due")]
    ScheduleDue {
        machine: String,
        root: String,
        path: String,
        sha256: String,
        due_ms: u64,
    },
    /// A `terminal.list` saw other listening ports of a running terminal than the one before
    /// (#1375); `listening_ports` is the full sorted list, empty when none are left.
    #[serde(rename = "terminal.ports_changed")]
    TerminalPortsChanged {
        terminal_id: String,
        listening_ports: Vec<u16>,
    },
    /// A device ran the pairing handshake of an offer (ADR 0037) and waits for
    /// `device.pair.confirm`; the user compares `check_code` with the one the device shows.
    #[serde(rename = "device.pair_requested")]
    DevicePairRequested {
        offer_id: String,
        name: String,
        check_code: String,
    },
    /// The pending device of the offer was added (`device_id`) or dropped.
    #[serde(rename = "device.pair_resolved")]
    DevicePairResolved {
        offer_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device_id: Option<String>,
    },
    /// The verify of a terminal started or ended (`Terminal.verify`).
    #[serde(rename = "terminal.verify_changed")]
    TerminalVerifyChanged {
        terminal_id: String,
        verify: crate::verify::Verify,
    },
}
