//! Hibernation of idle agents (ADR 0014, #903): a terminal whose agent has been `done` for
//! `agents.hibernateAfter` minutes gets the harness's exit input typed, and the server keeps what
//! a resume needs in `Terminal.hibernated`. The terminal and its shell are never closed. Resuming
//! and showing it are other work.
//!
//! Resuming (#904): the first controller attach of a hibernated terminal types the harness's
//! resume command line; an observer never does. An agent started with an account
//! (`terminal.set_account`, ADR 0031, #1351) is resumed with the same account's environment.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::agent::{ShellKind, command_line_with_env};
use poimen_core::settings::config_path;
use poimen_core::typed_line::typed;
use poimen_core::{accounts, harness, task_reach};
use poimen_protocol::account::{AccountEnv, TerminalSetAccount};
use poimen_protocol::{AgentStatus, Event, TerminalStatus};
use serde_json::{Value, json};

use crate::stream::TermStream;
use crate::{ApiResult, Server, Shared, TerminalEntry, invalid, lock, terminal_mut};

mod rules;

/// How long the PTY keeps the nudge size before it gets its own back.
const NUDGE_HOLD: Duration = Duration::from_millis(80);

/// Makes a full-screen program repaint for a client that just attached: the PTY is one row off
/// for a moment and then back (SIGWINCH twice), the grid keeps its size. A resize that arrives
/// meanwhile (the client fitting itself) wins and the size is not set back.
fn nudge_repaint(shared: &Arc<Shared>, terminal_id: &str) {
    let shared = Arc::clone(shared);
    let id = terminal_id.to_string();
    thread::spawn(move || {
        let size = {
            let mut inner = lock(&shared.inner);
            let Some(entry) = inner.terminals.iter_mut().find(|t| t.info.id == id) else {
                return;
            };
            let (cols, rows) = (entry.info.cols, entry.info.rows);
            let off = if rows > 1 { rows - 1 } else { rows + 1 };
            match entry.host.as_ref() {
                Some(host) if host.resize(cols, off).is_ok() => (cols, rows),
                _ => return,
            }
        };
        thread::sleep(NUDGE_HOLD);
        let mut inner = lock(&shared.inner);
        if let Some(entry) = inner.terminals.iter_mut().find(|t| t.info.id == id)
            && (entry.info.cols, entry.info.rows) == size
            && let Some(host) = entry.host.as_ref()
        {
            let _ = host.resize(size.0, size.1);
        }
    });
}

impl Shared {
    /// What a new controller of a terminal sets going: the resume of a hibernated agent and, on
    /// the alternate screen, the repaint nudge.
    pub(crate) fn controller_attached(self: &Arc<Self>, term: &TermStream, terminal_id: &str) {
        self.resume_hibernated(terminal_id);
        if term.alt_screen() {
            nudge_repaint(self, terminal_id);
        }
    }
}

/// How often the sweeper looks.
pub(crate) const SWEEP: Duration = Duration::from_secs(5);

/// How long a resumed agent has to report before the resume counts as failed.
pub(crate) const RESUME_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a resume waits for the exited agent's `gone` report before it gives up.
const EXIT_WAIT: Duration = Duration::from_secs(10);
/// Time for the shell to draw its prompt after the agent ended.
const PROMPT_SETTLE: Duration = Duration::from_millis(300);
const POLL: Duration = Duration::from_millis(50);

/// The user config, read now; `None` without a home, a file or valid JSON.
pub(crate) fn config_root(shared: &Shared) -> Option<Value> {
    let home = shared.home.as_deref()?;
    let text = std::fs::read_to_string(config_path(home)).ok()?;
    poimen_core::jsonc::from_str(&text).ok()
}

/// The environment of the account `name` for the harness `agent`, from the user config read now.
fn account_env(
    shared: &Shared,
    agent: &str,
    name: &str,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    let home = shared
        .home
        .as_deref()
        .ok_or("the server has no home directory")?;
    accounts::env_for(
        &config_root(shared).unwrap_or(Value::Null),
        home,
        agent,
        name,
    )
}

impl Shared {
    /// `terminal.set_account` (#1351): checks the account in the user settings, keeps its name on
    /// the terminal for a resume and answers the environment of the start. No account clears it.
    pub(crate) fn set_account(&self, p: TerminalSetAccount) -> ApiResult {
        let name = p
            .account
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty());
        let env = match name {
            Some(name) => account_env(self, &p.agent, name).map_err(invalid)?,
            None => Default::default(),
        };
        let mut inner = lock(&self.inner);
        let entry = terminal_mut(&mut inner, &p.terminal_id)?;
        if entry.info.status == TerminalStatus::Exited {
            return Err(invalid("the terminal has ended"));
        }
        // The start types nothing then: the running agent keeps the account it was started with.
        if entry.info.agent.is_some() {
            return Err(invalid("the terminal already has an agent"));
        }
        entry.info.account = name.map(str::to_owned);
        self.persist(&inner);
        Ok(json!(AccountEnv { env }))
    }
}

impl TerminalEntry {
    /// Notes the status of an agent report for hibernation and the account; answers whether a
    /// hibernation ended. Any report but `gone` means the agent runs again (the user came back):
    /// no longer hibernated. A `gone` that is not the server's own exit for a hibernation ends the
    /// agent the account was set for, so the next one, typed by hand, runs without it (#1351).
    pub(crate) fn note_status_for_resume(&mut self, status: AgentStatus) -> bool {
        if status != AgentStatus::Gone {
            return self.info.hibernated.take().is_some();
        }
        if self.info.hibernated.is_none() {
            self.info.account = None;
        }
        false
    }
}

/// The harnesses of the user config, read now (the defaults without a config).
pub(crate) fn harnesses_of(shared: &Shared) -> Vec<harness::Harness> {
    harnesses_in(config_root(shared).as_ref())
}

fn harnesses_in(root: Option<&Value>) -> Vec<harness::Harness> {
    match root.and_then(|r| r.get("harnesses")) {
        Some(v) => harness::resolve(v, &mut Vec::new()),
        None => harness::default_harnesses(),
    }
}

impl Shared {
    /// One pass at `now_ms`: hibernates every terminal the [`rules`] decide on.
    pub(crate) fn hibernate_sweep(&self, now_ms: u64) {
        let root = config_root(self);
        let after_minutes = rules::after_minutes(root.as_ref());
        // Off: the lock is not taken.
        if after_minutes.is_none() {
            return;
        }
        let harnesses = harnesses_in(root.as_ref());
        let mut typing = Vec::new();
        {
            let mut inner = lock(&self.inner);
            for entry in &mut inner.terminals {
                let state = rules::TerminalState {
                    hibernated: entry.info.hibernated.is_some(),
                    osc: entry.osc.is_some(),
                    sandboxed: entry.sandboxed,
                    controller: entry.stream.has_controller(),
                    draft: entry.stream.has_draft(),
                    last_input_ms: entry.last_input_ms,
                    has_host: entry.host.is_some(),
                    agent: entry.info.agent.as_ref(),
                    status_history: &entry.info.status_history,
                };
                let Some(decided) = rules::decide(state, now_ms, after_minutes, &harnesses) else {
                    continue;
                };
                let Some(writer) = entry.host.as_ref().map(|h| h.writer()) else {
                    continue;
                };
                // Set before typing, so a second pass never types again.
                entry.info.hibernated = Some(decided.hibernated.clone());
                self.publish(Event::TerminalHibernatedChanged {
                    terminal_id: entry.info.id.clone(),
                    hibernated: Some(decided.hibernated),
                });
                typing.push((writer, format!("{}\r", decided.exit_input)));
            }
            if typing.is_empty() {
                return;
            }
            self.persist(&inner);
        }
        for (writer, text) in typing {
            if let Err(e) = writer.write(text.as_bytes()) {
                self.log("hibernate", &format!("the exit input was not typed: {e}"));
            }
        }
    }
}

/// What a resume needs, taken under the lock.
struct Resume {
    /// The agent kind (harness id).
    agent: String,
    writer: crate::pty::PtyWriter,
    line: String,
}

impl Shared {
    /// A controller attached to `terminal_id`: when its agent is hibernated and no resume runs,
    /// types the harness's resume command once the shell is at its prompt, and waits for the
    /// agent's report (not for a kind that reports with its first turn: typing ends the
    /// hibernation then). Without one in time the hibernation ends, the shell stays and a
    /// `terminal.resume_failed` event names the failure.
    pub(crate) fn resume_hibernated(self: &Arc<Self>, terminal_id: &str) {
        let harnesses = harnesses_of(self);
        // The task record is read before the lock: an agent in a multi-repo task gets the
        // worktrees outside its cwd again (ADR 0029).
        let cwd = lock(&self.inner)
            .terminals
            .iter()
            .find(|t| t.info.id == terminal_id)
            .map(|t| t.info.cwd.clone());
        let reach = cwd.map_or_else(Default::default, |c| task_reach::reach_of(Path::new(&c)));
        // The account's directory is read before the lock too: the resume runs with it (#1351).
        let account = lock(&self.inner)
            .terminals
            .iter()
            .find(|t| t.info.id == terminal_id)
            .and_then(|t| Some((t.info.hibernated.clone()?.agent, t.info.account.clone()?)))
            .map(|(agent, name)| account_env(self, &agent, &name));
        let started = {
            let mut inner = lock(&self.inner);
            let Some(entry) = inner
                .terminals
                .iter_mut()
                .find(|t| t.info.id == terminal_id)
            else {
                return;
            };
            let Some(hibernated) = entry.info.hibernated.clone() else {
                return;
            };
            // A late host has nothing to type into yet: resumed once it is adopted.
            if entry.resuming || entry.is_late() {
                return;
            }
            let env = match account {
                Some(Err(e)) => Err(format!("the session was not resumed: {e}")),
                Some(Ok(env)) => Ok(env),
                None => Ok(Default::default()),
            };
            let plan = env.and_then(|env| {
                (|| {
                    let h = harnesses.iter().find(|h| h.id == hibernated.agent)?;
                    let argv = harness::build_resume_argv(h, &hibernated.session_id, &reach)?;
                    let kind = entry
                        .info
                        .program
                        .as_deref()
                        .map_or(ShellKind::Posix, ShellKind::of);
                    let line = command_line_with_env(&env, &argv[0], &argv[1..], kind)?;
                    let writer = entry.host.as_ref()?.writer();
                    Some(Resume {
                        agent: h.id.clone(),
                        writer,
                        line,
                    })
                })()
                .ok_or_else(|| {
                    format!(
                        "no way to resume the {} session in this terminal",
                        hibernated.agent
                    )
                })
            });
            if plan.is_ok() {
                entry.resuming = true;
            }
            plan
        };
        match started {
            Ok(plan) => {
                let shared = Arc::clone(self);
                let id = terminal_id.to_owned();
                thread::spawn(move || shared.run_resume(&id, plan));
            }
            Err(reason) => self.end_hibernation(terminal_id, Some(&reason)),
        }
    }

    fn run_resume(&self, id: &str, plan: Resume) {
        // The shell is at its prompt once the agent said it is gone.
        let exit_deadline = Instant::now() + EXIT_WAIT;
        loop {
            match self.resume_state(id) {
                ResumeState::Over => return,
                ResumeState::AgentGone => break,
                ResumeState::AgentRuns => {}
            }
            if Instant::now() >= exit_deadline {
                self.end_hibernation(id, Some("the agent has not exited, so it was not resumed"));
                return;
            }
            thread::sleep(POLL);
        }
        thread::sleep(PROMPT_SETTLE);
        if let Err(e) = plan.writer.write(typed(&plan.line).as_bytes()) {
            self.end_hibernation(id, Some(&format!("the resume command was not typed: {e}")));
            return;
        }
        // No report comes before the user's first prompt: typing the line is all there is to see.
        if harness::reports_with_first_turn(&plan.agent) {
            self.end_hibernation(id, None);
            return;
        }
        let timeout = Duration::from_millis(self.resume_timeout_ms.load(Ordering::SeqCst));
        let deadline = Instant::now() + timeout;
        loop {
            if self.resume_state(id) == ResumeState::Over {
                return;
            }
            if Instant::now() >= deadline {
                let reason = format!(
                    "the agent did not report within {} s; the shell is left at its prompt",
                    timeout.as_secs().max(1)
                );
                self.end_hibernation(id, Some(&reason));
                return;
            }
            thread::sleep(POLL);
        }
    }

    /// `Over` when the hibernation ended (the agent reported again, the terminal is gone).
    fn resume_state(&self, id: &str) -> ResumeState {
        let inner = lock(&self.inner);
        match inner.terminals.iter().find(|t| t.info.id == id) {
            Some(e) if e.info.hibernated.is_some() && e.info.status == TerminalStatus::Running => {
                match e.info.agent.as_ref() {
                    None => ResumeState::AgentGone,
                    Some(a) if a.status == AgentStatus::Gone => ResumeState::AgentGone,
                    Some(_) => ResumeState::AgentRuns,
                }
            }
            _ => ResumeState::Over,
        }
    }

    /// Ends the hibernation of `id` and the resume under way, with the failure to tell.
    fn end_hibernation(&self, id: &str, failure: Option<&str>) {
        let mut inner = lock(&self.inner);
        let Some(entry) = inner.terminals.iter_mut().find(|t| t.info.id == id) else {
            return;
        };
        entry.resuming = false;
        if entry.info.hibernated.take().is_none() {
            return;
        }
        self.publish(Event::TerminalHibernatedChanged {
            terminal_id: id.to_owned(),
            hibernated: None,
        });
        if let Some(reason) = failure {
            self.publish(Event::TerminalResumeFailed {
                terminal_id: id.to_owned(),
                reason: reason.to_owned(),
            });
        }
        self.persist(&inner);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResumeState {
    AgentRuns,
    AgentGone,
    Over,
}

impl Server {
    /// How long a resumed agent has to report before the resume counts as failed (default 30 s).
    pub fn set_resume_timeout(&self, timeout: Duration) {
        let ms = u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX);
        self.shared
            .resume_timeout_ms
            .store(ms, std::sync::atomic::Ordering::SeqCst);
    }

    /// One pass of the hibernation sweeper at the given time in milliseconds (ADR 0014, #903);
    /// `serve` runs it on a timer, tests call this with a clock of their own. Take it before
    /// `serve`, which consumes the server.
    pub fn hibernate_sweeper(&self) -> impl Fn(u64) + Send + Sync + 'static {
        let shared = Arc::clone(&self.shared);
        move |now_ms| shared.hibernate_sweep(now_ms)
    }
}
