//! The rules of ADR 0014: whether a terminal is hibernated. They decide from values only; the
//! sweep in [`super`] collects them and applies the answer.

use poimen_core::harness::Harness;
use poimen_core::settings::hibernate_after_minutes;
use poimen_protocol::status::StatusChange;
use poimen_protocol::{AgentInfo, AgentStatus, Hibernated};
use serde_json::Value;

use crate::agent_prompt::holds_input;

/// The idle time of the user config; `None` while hibernation is off (no config, no key, `0`, or
/// an invalid value).
pub(super) fn after_minutes(root: Option<&Value>) -> Option<u64> {
    hibernate_after_minutes(root?).ok().flatten()
}

/// What the rules need to know of a terminal.
#[derive(Debug, Clone, Copy)]
pub(super) struct TerminalState<'a> {
    /// It is hibernated already.
    pub hibernated: bool,
    /// Its program reports the status itself (OSC 7501).
    pub osc: bool,
    pub sandboxed: bool,
    pub controller: bool,
    /// A client holds a draft in the app's prompt bar (#1163).
    pub draft: bool,
    /// When input last reached it, in milliseconds.
    pub last_input_ms: Option<u64>,
    /// A PTY host can be typed into.
    pub has_host: bool,
    pub agent: Option<&'a AgentInfo>,
    pub status_history: &'a [StatusChange],
}

/// A terminal to hibernate: what to keep for the resume and what to type, without Enter.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Hibernation {
    pub hibernated: Hibernated,
    pub exit_input: String,
}

/// Hibernation of `terminal` at `now_ms`; `None` unless it meets all of the rules of the ADR.
pub(super) fn decide(
    terminal: TerminalState<'_>,
    now_ms: u64,
    after_minutes: Option<u64>,
    harnesses: &[Harness],
) -> Option<Hibernation> {
    let after_ms = after_minutes?.saturating_mul(60_000);
    if terminal.hibernated
        || terminal.osc
        // Its resume would type the bare command: unsandboxed (ADR 0044).
        || terminal.sandboxed
        || terminal.controller
        || !terminal.has_host
    {
        return None;
    }
    let agent = terminal.agent?;
    if agent.status != AgentStatus::Done {
        return None;
    }
    let kind = agent.agent.as_deref()?;
    let session = agent.session_id.as_deref().filter(|s| !s.is_empty())?;
    let since = agent.status_since?;
    if now_ms.saturating_sub(since) < after_ms {
        return None;
    }
    // A draft or input after `done`: the exit input would land in it.
    if holds_input(terminal.draft, terminal.last_input_ms, since) {
        return None;
    }
    let harness = harnesses.iter().find(|h| h.id == kind)?;
    let exit_input = harness
        .exit_input
        .as_deref()
        .filter(|e| !e.trim().is_empty())?;
    if harness.resume_args.is_empty() {
        return None;
    }
    // `notify` of Codex reports `done` also while its hooks are not trusted, and then nothing
    // reports `gone` for the resume to wait for. Another status from `codex` shows that a hook
    // reported here.
    if kind == "codex"
        && !terminal
            .status_history
            .iter()
            .any(|c| c.status != AgentStatus::Done && c.source.as_deref() == Some(kind))
    {
        return None;
    }
    Some(Hibernation {
        hibernated: Hibernated {
            agent: kind.to_owned(),
            session_id: session.to_owned(),
            since: now_ms,
        },
        exit_input: exit_input.to_owned(),
    })
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
