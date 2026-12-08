//! The signal stage (ADR 0033, #1628): with `limits.signal.enabled`, a working agent whose account
//! is at a hard threshold gets the harness's interrupt input typed, once per terminal and window
//! reset. No process gets a signal; the agent and its terminal stay.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use poimen_core::limit_gate;
use poimen_core::usage::{Login, window_label};
use poimen_protocol::{AgentStatus, CLAUDE_AGENT, OPENCODE_AGENT, Paused};

use super::{Account, Providers, running_account};
use crate::hibernate::harnesses_of;
use crate::{Shared, TerminalEntry, lock, now_millis};

/// A new server does not know which agents a hook holds until each hook asked again
/// ([`crate::claude_hold::POLL`]); with the pause on it interrupts none before.
const HOLDS_KNOWN: Duration = Duration::from_secs(45);

/// The windows each terminal was interrupted for that have not reset, by terminal id.
pub(super) type Interrupted = HashMap<String, Vec<(Account, Paused)>>;

/// The accounts at a hard threshold and their windows there.
type Reached = BTreeMap<Account, Vec<Paused>>;

/// The account of the working agent of `entry` and its reached windows that `done` (what the
/// terminal was interrupted for) does not have; `None` when it is not to be interrupted.
fn to_interrupt(
    entry: &TerminalEntry,
    reached: &Reached,
    done: &Interrupted,
    providers: &Providers,
) -> Option<(Account, Vec<Paused>)> {
    // `osc`: the program says itself what it is, so nothing proves it runs on this machine's login.
    if entry.info.paused.is_some() || entry.osc.is_some() {
        return None;
    }
    if entry.info.agent.as_ref()?.status != AgentStatus::Working {
        return None;
    }
    let account = running_account(&entry.info, providers)?;
    let done = done.get(&entry.info.id).map_or(&[][..], Vec::as_slice);
    let fresh: Vec<Paused> = reached
        .get(&account)?
        .iter()
        // By name: the endpoint's reset time of one window differs by fractions of a second.
        .filter(|w| {
            !done
                .iter()
                .any(|(a, d)| *a == account && d.window == w.window)
        })
        .cloned()
        .collect();
    (!fresh.is_empty()).then_some((account, fresh))
}

/// Whether the Claude session `session` runs on `login`: its transcript is in that directory. An
/// agent started by hand with another `CLAUDE_CONFIG_DIR` has it elsewhere.
fn has_session(login: &Login, session: &str, home: &Path) -> bool {
    let dir = match login {
        Login::Dir(dir) => dir.clone(),
        Login::Default => home.join(".claude"),
    };
    let file = format!("{session}.jsonl");
    std::fs::read_dir(dir.join("projects"))
        .is_ok_and(|all| all.flatten().any(|d| d.path().join(&file).is_file()))
}

fn reason(account: &Account, windows: &[Paused]) -> String {
    let windows: Vec<String> = windows
        .iter()
        .map(|w| {
            let resets = w.resets_at.as_deref().unwrap_or("at an unknown time");
            format!("{} (resets {resets})", window_label(&w.window))
        })
        .collect();
    format!(
        "the {} account {} is at the hard threshold of {}",
        account.0,
        account.1,
        windows.join(", ")
    )
}

impl Shared {
    /// One pass: interrupts every working agent that meets the rules of the stage.
    pub(super) fn signal_sweep(&self, now: Instant, logins: Vec<(Account, Login)>, home: &Path) {
        let signal = limit_gate::signal_in(Some(home));
        if !signal.enabled {
            return;
        }
        let now_ms = now_millis();
        let snapshot = self.readings();
        let logins: BTreeMap<Account, Login> = logins.into_iter().collect();
        let mut reached: Reached = logins
            .keys()
            .map(|account| {
                let found = snapshot.find(account.0, &account.1);
                let windows = limit_gate::windows_at(found, &signal.thresholds, now_ms);
                (account.clone(), windows)
            })
            .collect();
        // The budgets have no login.
        let budget_ms = self.reading_clock(OPENCODE_AGENT);
        for found in snapshot
            .accounts
            .iter()
            .filter(|a| a.agent == OPENCODE_AGENT)
        {
            let windows = limit_gate::windows_at(Some(found), &signal.thresholds, budget_ms);
            reached.insert((OPENCODE_AGENT, found.account.clone()), windows);
        }
        let holds_known = now.saturating_duration_since(self.limits.started) >= HOLDS_KNOWN;
        if !holds_known && limit_gate::pause_in(Some(home)).enabled {
            reached.retain(|account, _| account.0 != CLAUDE_AGENT);
        }

        let mut candidates = Vec::new();
        {
            let inner = lock(&self.inner);
            let mut done = lock(&self.limits.interrupted);
            let providers = lock(&self.limits.providers);
            let ids: HashSet<&str> = inner.terminals.iter().map(|t| &*t.info.id).collect();
            done.retain(|id, windows| {
                windows.retain(|((agent, name), w)| {
                    let found = snapshot.find(agent, name);
                    let now = if *agent == OPENCODE_AGENT {
                        budget_ms
                    } else {
                        now_ms
                    };
                    limit_gate::release_lasts(w, found, &signal.thresholds, now)
                });
                ids.contains(&**id) && !windows.is_empty()
            });
            for entry in &inner.terminals {
                if let Some((account, _)) = to_interrupt(entry, &reached, &done, &providers) {
                    let session = entry.info.agent.as_ref().and_then(|a| a.session_id.clone());
                    candidates.push((entry.info.id.clone(), account, session));
                }
            }
        }
        // Reads directories, so without the lock.
        candidates.retain(|(_, account, session)| {
            account.0 != CLAUDE_AGENT
                || session.as_deref().is_some_and(|session| {
                    logins
                        .get(account)
                        .is_some_and(|login| has_session(login, session, home))
                })
        });
        if candidates.is_empty() {
            return;
        }

        let harnesses = harnesses_of(self);
        for (id, account, session) in candidates {
            let Some(input) = harnesses
                .iter()
                .find(|h| h.id == account.0)
                .and_then(|h| h.interrupt_input.as_deref())
            else {
                continue;
            };
            // Looked at again: the agent may be done or held by now.
            let (writer, windows) = {
                let inner = lock(&self.inner);
                let mut done = lock(&self.limits.interrupted);
                let Some(entry) = inner.terminals.iter().find(|t| t.info.id == id) else {
                    continue;
                };
                let providers = lock(&self.limits.providers);
                let Some((now_on, windows)) = to_interrupt(entry, &reached, &done, &providers)
                else {
                    continue;
                };
                let now_session = entry.info.agent.as_ref().and_then(|a| a.session_id.clone());
                let Some(host) = entry.host.as_ref() else {
                    continue;
                };
                if (now_on, now_session) != (account.clone(), session) {
                    continue;
                }
                // Before typing, so that another pass never types again.
                let record = windows.iter().map(|w| (account.clone(), w.clone()));
                done.entry(id.clone()).or_default().extend(record);
                (host.writer(), windows)
            };
            let why = reason(&account, &windows);
            let line = match writer.write(input.as_bytes()) {
                Ok(()) => format!("interrupted the agent in {id}: {why}"),
                Err(e) => format!("the agent in {id} was not interrupted: {e}; {why}"),
            };
            self.log("limits", &line);
        }
    }
}
