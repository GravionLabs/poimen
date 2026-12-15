//! What a device connection (a paired phone through the relay) may call: one closed list,
//! enforced by the server and nowhere else (ADR 0037, "What a phone may call").
//!
//! Every method not named here is refused with `not_allowed` before `dispatch` or attach: terminal
//! input, attach and control, starting terminals or agents, settings, grants, confirmations, files
//! and `device.*`. A new method stays refused until it is added here on purpose.

use poimen_protocol::Event;

/// Who is on the other end of a connection; set when the server accepts it, never changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Role {
    /// The local socket: the app, the console, hooks and `poimen mcp`.
    Local,
    /// A paired device: only the methods of [`allows`].
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the relay client opens device connections (ADR 0037)"
        )
    )]
    Device { device_id: String },
}

/// Whether a device connection may call `method`. A match, so the list is one place in the code;
/// add `agent.prompt` and `agent.answer` here once the server has them.
pub(crate) fn allows(method: &str) -> bool {
    match method {
        // The server's version, for the connection check.
        "ping"
        // The spaces and their tabs.
        | "space.list"
        // The terminals with their agent status and its message.
        | "terminal.list"
        // Status and space events only, see `shows`.
        | "events.subscribe" => true,
        _ => false,
    }
}

/// Whether a device's subscription gets `event`: spaces, tabs, the terminal list and agent
/// status, never terminal output, confirmations, grants or runs. Without a wildcard, so a new
/// event needs a decision here.
pub(crate) fn shows(event: &Event) -> bool {
    match event {
        Event::SpaceCreated { .. }
        | Event::SpaceRenamed { .. }
        | Event::SpaceClosed { .. }
        | Event::SpaceChanged { .. }
        | Event::TabCreated { .. }
        | Event::TabChanged { .. }
        | Event::TabClosed { .. }
        | Event::TerminalCreated { .. }
        | Event::TerminalRenamed { .. }
        | Event::TerminalClosed { .. }
        | Event::TerminalExited { .. }
        | Event::AgentStatusChanged { .. } => true,
        Event::TerminalOutput { .. }
        | Event::TerminalResized { .. }
        | Event::TerminalDetached { .. }
        | Event::TerminalControllerAttached { .. }
        | Event::TerminalControllerDetached { .. }
        | Event::TerminalTokensChanged { .. }
        | Event::ServerClientsChanged { .. }
        | Event::ServerAwakeChanged { .. }
        | Event::LimitsChanged { .. }
        | Event::RunEvents { .. }
        | Event::AgentConfirmRequested { .. }
        | Event::AgentConfirmResolved { .. }
        | Event::AgentGrantRequested { .. }
        | Event::AgentGrantResolved { .. }
        | Event::AgentWorktreeRuleRequested { .. }
        | Event::AgentWorktreeRuleResolved { .. }
        | Event::AgentGrantsChanged { .. }
        | Event::AgentWrote { .. }
        | Event::TerminalRecordsChanged { .. }
        | Event::TerminalHibernatedChanged { .. }
        | Event::TerminalResumeFailed { .. }
        | Event::ScriptsChanged { .. }
        | Event::ScheduleDue { .. }
        | Event::TerminalPortsChanged { .. } => false,
    }
}

#[cfg(test)]
#[path = "device_allow_tests.rs"]
mod tests;
