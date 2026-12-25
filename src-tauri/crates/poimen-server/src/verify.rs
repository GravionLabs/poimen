//! The verify of a report: a `succeeded` report starts the project's trusted `verify` in a
//! terminal of its own, in a tab at the end of the reporting terminal's space. Its state is
//! `Terminal.verify` of the reporting terminal and every change is `terminal.verify_changed`.
//! The exit of the verify terminal ([`Shared::verify_ended`]) or the sweep
//! ([`Shared::verify_sweep`]: timeout, lost terminal) ends it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use poimen_core::project_verify::{
    VerifyCommand, VerifyPolicy, VerifyRun, verify_argv, verify_run,
};
use poimen_core::sandbox_roots;
use poimen_protocol::report::AgentReport;
use poimen_protocol::verify::{Verify, VerifyStatus};
use poimen_protocol::{Event, Terminal, TerminalCreate, TerminalStatus};

use crate::tab_ops::{drop_terminal, publish_all};
use crate::terminal_start::Starting;
use crate::{Inner, Server, Shared, TerminalEntry, lock, now_millis, start_terminal};

const NAME: &str = "verify";
const TAIL_LINES: usize = 20;
const TAIL_CHARS: usize = 200;

/// The running verify terminals whose reporting terminal was closed, with their deadline: they
/// keep their time limit. In memory only.
#[derive(Default)]
pub(crate) struct VerifyOrphans(Mutex<Vec<(String, u64)>>);

/// What to run for a report.
pub(super) struct Planned {
    command: VerifyCommand,
    dir: PathBuf,
}

/// A verify that is stored as `running` and whose terminal is to be started.
pub(super) struct Pending {
    reporter: String,
    space_id: String,
    command: String,
    dir: PathBuf,
    started_at: u64,
    dispatch: Option<String>,
    /// Held from the hold that stored the verify, so no sweep takes it for lost. `None` while
    /// the server shuts down: nothing starts, and the next one's sweep ends the verify.
    starting: Option<Starting>,
}

impl Pending {
    /// Whether the reporter's verify is still this one, waiting for its terminal.
    fn waits(&self, inner: &Inner) -> bool {
        inner.terminals.iter().any(|t| {
            t.info.id == self.reporter
                && t.info.verify.as_ref().is_some_and(|v| {
                    v.status == VerifyStatus::Running
                        && v.terminal.is_none()
                        && v.started_at == self.started_at
                        && v.dispatch == self.dispatch
                })
        })
    }
}

/// The key of a starting verify in `Shared::starts`.
fn start_key(reporter: &str) -> String {
    format!("verify:{reporter}")
}

/// At most [`TAIL_CHARS`] characters of `line`, without control characters.
fn clean(line: &str) -> String {
    let plain = line.chars().filter(|c| !c.is_control());
    plain.take(TAIL_CHARS).collect()
}

/// The last non-empty lines of the screen.
fn tail(entry: &TerminalEntry) -> Vec<String> {
    let (rows, _) = entry.stream.screen_text();
    let mut lines: Vec<String> = rows
        .iter()
        .map(|r| clean(&r.text))
        .filter(|l| !l.trim().is_empty())
        .collect();
    lines.split_off(lines.len().saturating_sub(TAIL_LINES))
}

/// Takes the leaf of the verify terminal out of the layout and closes it.
fn close(shared: &Shared, inner: &mut Inner, terminal_id: &str) {
    let events = inner.layout.remove_terminal(terminal_id);
    publish_all(shared, events);
    drop_terminal(shared, inner, terminal_id);
}

impl Shared {
    /// What a `succeeded` report of the terminal runs, if anything. Asks git, so without `inner`.
    pub(super) fn plan_verify(&self, terminal_id: &str) -> Option<Planned> {
        let home = self.home.as_deref()?;
        let cwd = lock(&self.inner)
            .terminals
            .iter()
            .find(|t| t.info.id == terminal_id)
            .map(|t| t.info.cwd.clone())
            .filter(|cwd| !cwd.is_empty())?;
        let run =
            sandbox_roots::with_dir(&self.sandbox_dir(), || verify_run(home, Path::new(&cwd)));
        match run {
            VerifyRun::Run { command, dir } => Some(Planned { command, dir }),
            VerifyRun::None | VerifyRun::Untrusted | VerifyRun::Sandboxed => None,
        }
    }

    /// Stores the reporter's verify as `running` and closes the terminal of its earlier one.
    pub(super) fn begin_verify(
        self: &Arc<Self>,
        inner: &mut Inner,
        reporter: &str,
        planned: Planned,
        report: &AgentReport,
    ) -> Option<Pending> {
        let starting = self.starting(inner, &start_key(reporter)).ok();
        let entry = inner.terminals.iter_mut().find(|t| t.info.id == reporter)?;
        let Planned { command, dir } = planned;
        let verify = Verify {
            status: VerifyStatus::Running,
            command: command.command,
            exit_code: None,
            tail: Vec::new(),
            terminal: None,
            started_at: now_millis(),
            ended_at: None,
            timeout_ms: u64::from(command.timeout_minutes) * 60_000,
            dispatch: report.dispatch.clone(),
            send_back: command.policy == VerifyPolicy::Return,
            returns: 0,
            on_demand: false,
        };
        let pending = Pending {
            reporter: reporter.to_owned(),
            space_id: entry.info.space_id.clone(),
            command: verify.command.clone(),
            dir,
            started_at: verify.started_at,
            dispatch: verify.dispatch.clone(),
            starting,
        };
        let earlier = entry.info.verify.as_ref().and_then(|v| v.terminal.clone());
        self.set_verify(entry, verify);
        if let Some(earlier) = earlier {
            close(self, inner, &earlier);
        }
        Some(pending)
    }

    /// Starts the verify terminal; a start that fails ends the verify as `failed`.
    pub(super) fn start_verify(self: &Arc<Self>, pending: Pending) {
        let inner = lock(&self.inner);
        if pending.starting.is_none() || !pending.waits(&inner) {
            return;
        }
        let create = TerminalCreate {
            space_id: pending.space_id.clone(),
            cwd: Some(pending.dir.to_string_lossy().into_owned()),
            name: Some(NAME.to_owned()),
            command: Some(verify_argv(&pending.command)),
            started_by: Some(pending.reporter.clone()),
            ..Default::default()
        };
        let started = start_terminal(self, inner, create, None, |inner| {
            // Replaced, timed out or the reporter closed while the host started.
            match pending.waits(inner) {
                true => Ok(()),
                false => Err(crate::not_found("verify of terminal", &pending.reporter)),
            }
        });
        let failed = match started {
            Ok((mut inner, terminal)) => match self.place_verify(&mut inner, &pending, &terminal) {
                Ok(()) => return,
                Err((_, e)) => {
                    drop_terminal(self, &mut inner, &terminal.id);
                    self.fail_start(&mut inner, &pending, &e)
                }
            },
            Err((_, e)) => self.fail_start(&mut lock(&self.inner), &pending, &e),
        };
        if let Some(e) = failed {
            let reporter = &pending.reporter;
            self.log("verify", &format!("terminal {reporter}: not started: {e}"));
        }
    }

    /// The tab of the started verify terminal, and its id in the reporter's verify.
    fn place_verify(
        &self,
        inner: &mut Inner,
        pending: &Pending,
        terminal: &Terminal,
    ) -> Result<(), crate::tabs::Failure> {
        let events = inner.layout.add_tab(
            &terminal.space_id,
            self.new_id("tab"),
            terminal.name.clone(),
            &terminal.id,
        )?;
        self.apply(inner, events);
        let reporter = inner
            .terminals
            .iter_mut()
            .find(|t| t.info.id == pending.reporter);
        if let Some(entry) = reporter
            && let Some(mut verify) = entry.info.verify.clone()
        {
            verify.terminal = Some(terminal.id.clone());
            self.set_verify(entry, verify);
        }
        self.persist(inner);
        Ok(())
    }

    /// Ends a verify that could not be started; `None` when it is no longer the reporter's.
    fn fail_start(&self, inner: &mut Inner, pending: &Pending, error: &str) -> Option<String> {
        if !pending.waits(inner) {
            return None;
        }
        let entry = inner
            .terminals
            .iter_mut()
            .find(|t| t.info.id == pending.reporter)?;
        let mut verify = entry.info.verify.clone()?;
        verify.status = VerifyStatus::Failed;
        verify.tail = vec![clean(&error.replace(['\r', '\n'], " "))];
        verify.ended_at = Some(now_millis());
        self.set_verify(entry, verify);
        self.persist(inner);
        Some(error.to_owned())
    }

    /// Stores and publishes; the caller persists.
    fn set_verify(&self, entry: &mut TerminalEntry, verify: Verify) {
        entry.info.verify = Some(verify.clone());
        self.publish(Event::TerminalVerifyChanged {
            terminal_id: entry.info.id.clone(),
            verify,
        });
    }

    /// The process of `terminal_id` ended. Stores the result when it is a running verify, closes
    /// the terminal of a passed one, and answers whether the exited terminal stays in its tab.
    pub(crate) fn verify_ended(
        &self,
        inner: &mut Inner,
        terminal_id: &str,
        exit_code: Option<u32>,
    ) -> bool {
        let Some(reporter) = inner.terminals.iter().position(|t| {
            t.info.verify.as_ref().is_some_and(|v| {
                v.status == VerifyStatus::Running && v.terminal.as_deref() == Some(terminal_id)
            })
        }) else {
            return false;
        };
        let Some(mut verify) = inner.terminals[reporter].info.verify.clone() else {
            return false;
        };
        let passed = exit_code == Some(0);
        verify.status = match passed {
            true => VerifyStatus::Passed,
            false => VerifyStatus::Failed,
        };
        verify.exit_code = exit_code;
        verify.ended_at = Some(now_millis());
        let ran = inner.terminals.iter().find(|t| t.info.id == terminal_id);
        verify.tail = ran.map(tail).unwrap_or_default();
        let stays = !passed || verify.on_demand;
        self.set_verify(&mut inner.terminals[reporter], verify);
        self.persist(inner);
        if !stays {
            close(self, inner, terminal_id);
        }
        stays
    }

    /// The entry of a terminal is being closed: a verify it waits for keeps its time limit.
    pub(crate) fn verify_abandoned(&self, info: &Terminal) {
        let Some(verify) = info.verify.as_ref() else {
            return;
        };
        if verify.status == VerifyStatus::Running
            && let Some(terminal) = verify.terminal.clone()
        {
            let deadline = verify.started_at.saturating_add(verify.timeout_ms);
            lock(&self.verify.0).push((terminal, deadline));
        }
    }

    /// One pass at `now_ms`: ends the running verifies that are over their time or whose
    /// terminal is gone.
    pub(crate) fn verify_sweep(&self, now_ms: u64) {
        let mut inner = lock(&self.inner);
        let due: Vec<String> = {
            let mut orphans = lock(&self.verify.0);
            let due = orphans.iter().filter(|(_, at)| now_ms > *at);
            let due = due.map(|(id, _)| id.clone()).collect();
            orphans.retain(|(_, at)| now_ms <= *at);
            due
        };
        for terminal in due {
            // Closed with its reporter, or ended by itself.
            if !inner.terminals.iter().any(|t| t.info.id == terminal) {
                continue;
            }
            self.log("verify", &format!("terminal {terminal}: timed out"));
            close(self, &mut inner, &terminal);
        }
        let running: Vec<String> = inner
            .terminals
            .iter()
            .filter(|t| {
                let verify = t.info.verify.as_ref();
                verify.is_some_and(|v| v.status == VerifyStatus::Running)
            })
            .map(|t| t.info.id.clone())
            .collect();
        let mut changed = false;
        for reporter in running {
            let Some(index) = inner.terminals.iter().position(|t| t.info.id == reporter) else {
                continue;
            };
            let Some(mut verify) = inner.terminals[index].info.verify.clone() else {
                continue;
            };
            let ran = verify
                .terminal
                .as_deref()
                .and_then(|id| inner.terminals.iter().find(|t| t.info.id == id));
            // An exited one whose exit set nothing is only its history, lost over a restart.
            let lost = match ran {
                Some(t) => t.info.status == TerminalStatus::Exited,
                None => verify.terminal.is_some() || !self.is_starting(&start_key(&reporter)),
            };
            let timed_out = now_ms.saturating_sub(verify.started_at) > verify.timeout_ms;
            if !timed_out && !lost {
                continue;
            }
            verify.status = match timed_out {
                true => VerifyStatus::TimedOut,
                false => VerifyStatus::Failed,
            };
            verify.tail = ran.map(tail).unwrap_or_default();
            verify.ended_at = Some(now_ms);
            let why = match timed_out {
                true => "timed out",
                false => "its terminal is gone",
            };
            self.log("verify", &format!("terminal {reporter}: {why}"));
            let terminal = verify.terminal.clone().filter(|_| timed_out);
            self.set_verify(&mut inner.terminals[index], verify);
            changed = true;
            if let Some(terminal) = terminal {
                close(self, &mut inner, &terminal);
            }
        }
        if changed {
            self.persist(&inner);
        }
    }
}

impl Server {
    /// One pass of the verify sweep as a function of `now_ms`; for tests, which have no clock to
    /// wait for and give `serve` the server.
    #[doc(hidden)]
    pub fn verify_sweeper(&self) -> impl Fn(u64) + Send + Sync + 'static {
        let shared = Arc::clone(&self.shared);
        move |now_ms| shared.verify_sweep(now_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tail_line_has_no_control_characters_and_at_most_200_characters() {
        assert_eq!(clean("a\u{1b}[31m\tb\u{7}"), "a[31mb");
        assert_eq!(clean(&"é".repeat(250)).chars().count(), 200);
    }
}
