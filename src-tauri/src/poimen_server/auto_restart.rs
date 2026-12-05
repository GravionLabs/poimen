//! The automatic restart of an outdated server (#1293, amends ADR 0009).
//!
//! An outdated local server is restarted without asking only when the restart loses nothing: it
//! reads the terminal list of the running server first, and every terminal must run in a host the
//! next server adopts (`survives_restart`). A grant, or an event subscription of a client other
//! than the app (an MCP `wait_agent`/`wait_any`, a scripted run, an open TUI: the restart ends
//! their connection), holds it; so do the app's own prompt drafts and pending questions, which the
//! frontend checks before it asks. A held restart leaves the notice and the confirmation as they
//! were. An incompatible server, a newer one and the server of a machine are never restarted here.

use poimen_client::protocol::ClientKind;

use super::{Ping, Runner, StartError, SystemRunner, restart};
use crate::backend::Outcome;

/// What a restart of the running server would touch, read from it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Survey {
    /// Every terminal of the running server: its name and whether the next server adopts it.
    pub terminals: Vec<(String, bool)>,
    /// The active write grants (ADR 0018).
    pub grants: usize,
    /// The kinds of the event subscriptions of clients other than the app.
    pub watchers: Vec<ClientKind>,
}

impl Survey {
    /// Why the restart would lose something; `None` when it loses nothing.
    pub fn held_by(&self) -> Option<String> {
        let ending: Vec<&str> = self
            .terminals
            .iter()
            .filter(|(_, survives)| !survives)
            .map(|(name, _)| name.as_str())
            .collect();
        if !ending.is_empty() {
            return Some(format!(
                "a restart would end {} terminal(s): {}",
                ending.len(),
                ending.join(", ")
            ));
        }
        if self.grants > 0 {
            return Some(format!("{} write grant(s) are active", self.grants));
        }
        if !self.watchers.is_empty() {
            return Some(format!(
                "{} other client(s) wait for events of the server (an MCP wait, a scripted run or the TUI)",
                self.watchers.len()
            ));
        }
        None
    }
}

/// Reads what a restart would touch; faked in tests.
pub trait Surveyor {
    fn survey(&self) -> Result<Survey, String>;
}

impl Surveyor for SystemRunner {
    fn survey(&self) -> Result<Survey, String> {
        let ping = self.client.ping().map_err(|e| e.to_string())?;
        let terminals = self
            .client
            .list_terminals(None)
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|t| {
                let name = if t.name.is_empty() { t.id } else { t.name };
                (name, t.survives_restart)
            })
            .collect();
        let grants = self
            .client
            .agent_grants()
            .map_err(|e| e.to_string())?
            .grants
            .len();
        let watchers = ping
            .clients
            .into_iter()
            .filter(|k| *k != ClientKind::App)
            .collect();
        Ok(Survey {
            terminals,
            grants,
            watchers,
        })
    }
}

/// What [`auto_restart`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Auto {
    /// The outdated server was replaced; the bundled one answers.
    Restarted,
    /// Nothing was stopped: the reason. The notice and the confirmation stay.
    Held(String),
    /// The restart ran, but a server older than the bundled one (or another) answers afterwards.
    StillOutdated(String),
}

/// Restarts the running server when it is outdated and the restart loses nothing; see the module.
/// An `Err` is a restart that ran and failed.
pub fn auto_restart(runner: &(impl Runner + Surveyor)) -> Result<Auto, StartError> {
    // Only an outdated server: a newer one answers `Answers`, an incompatible one is left alone.
    if !matches!(runner.ping(), Ping::Outdated { .. }) {
        return Ok(Auto::Held("the running server is not outdated".into()));
    }
    let survey = match runner.survey() {
        Ok(survey) => survey,
        Err(e) => {
            return Ok(Auto::Held(format!(
                "could not read the running server: {e}"
            )));
        }
    };
    if let Some(reason) = survey.held_by() {
        return Ok(Auto::Held(reason));
    }
    match restart(runner)? {
        Outcome::Started | Outcome::AlreadyRunning => Ok(Auto::Restarted),
        Outcome::Outdated { running, .. } => Ok(Auto::StillOutdated(format!(
            "poimen-server {running} still runs after the restart"
        ))),
        Outcome::Incompatible { running, protocol } => Ok(Auto::StillOutdated(format!(
            "poimen-server {running} (protocol {protocol}) runs after the restart"
        ))),
        Outcome::Disabled => Ok(Auto::StillOutdated(
            "no server runs after the restart".into(),
        )),
    }
}

#[cfg(test)]
#[path = "auto_restart_tests.rs"]
mod tests;
