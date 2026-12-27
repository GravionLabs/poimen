//! Firing the schedules of agent scripts (#1597, ADR 0020 "Scheduler"): at each due time of a
//! registration the server reads the script file again; only the content of the registered hash,
//! trusted with the schedule consent, starts `agent-scripts run <file> --expect-sha256=<hash>
//! --triggered --dir=<root>` as the process of a new terminal (no shell) in the space of the root.
//! A space that does not exist is created with only that terminal, no layout. The rules of the
//! command schedules hold: the handled due time is on disk before the start, one catch-up within
//! the grace time, no overlap, the runs per day and the global pause. The result is the runner's
//! exit code (ADR 0019 "Output").

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

use agent_scripts::format;
use poimen_core::gh_aw_events::EventTrigger;
use poimen_core::github::{Repo, repo_of};
use poimen_core::github_triggers::{self, GithubTrigger};
use poimen_core::schedules::{GRACE_MS, Schedules, Timing};
use poimen_core::script_trust::{TrustedScripts, trusted_scripts};
use poimen_core::{gui_path, limit_gate};
use poimen_protocol::{
    DEFAULT_ACCOUNT, Event, Placement, ScheduleOutcome, ScheduleResult, ScheduleRun, ScriptEvent,
    Space, TerminalCreate,
};

use super::alerts::{Alerts, Subject};
use super::scripts::{self, AnyTrigger, ScriptRegistration, StoredTrigger};
use super::{DAY_MS, KEEP_RUNS, SPACES, same_place};
use crate::{Shared, lock, start_terminal, store};

/// What a read of the script file at a sweep found.
pub(super) struct Reading {
    /// The hash of the registration the read was made for.
    sha256: String,
    /// The valid triggers of a read that matched the registration; `None` when the read gives
    /// none to trust (then the stored ones of the last good read tell the due times).
    triggers: Option<Vec<StoredTrigger>>,
    /// The GitHub triggers of the read when the script is a bot's (#1843).
    github: Vec<GithubTrigger>,
    /// Why nothing of the script starts.
    pub(super) blocked: Option<String>,
    /// Why a due time or a bot's trigger starts nothing: it has no issue or pull request.
    needs_event: Option<String>,
    /// The event triggers of a gh-aw workflow (#2193) and the repository they watch.
    pub(super) events: Vec<EventTrigger>,
    pub(super) repo: Option<Repo>,
    pub(super) prompt: String,
    /// The name of the script, for its terminal.
    name: String,
    /// The harness of the script; empty when it could not be read.
    harness: String,
    /// A gh-aw workflow of `claude` with `safe-outputs`: `script-run` collects them (#2200).
    safe_outputs: bool,
}

impl Reading {
    /// What [`ScriptRegistration::due`] needs, for a run of one of several events.
    pub(super) fn for_run(&self) -> Self {
        Self {
            sha256: self.sha256.clone(),
            triggers: None,
            github: Vec::new(),
            blocked: None,
            needs_event: None,
            events: Vec::new(),
            repo: None,
            prompt: String::new(),
            name: self.name.clone(),
            harness: self.harness.clone(),
            safe_outputs: self.safe_outputs,
        }
    }
}

/// A run the sweep decided to start.
pub(super) struct ScriptDue {
    pub(super) root: String,
    pub(super) path: String,
    sha256: String,
    pub(super) name: String,
    pub(super) harness: String,
    due_ms: u64,
    safe_outputs: bool,
    /// The issue or pull request of an event trigger.
    pub(super) event: Option<ScriptEvent>,
}

impl ScriptDue {
    pub(super) fn key(&self) -> String {
        format!("script|{}|{}", self.root, self.path)
    }
}

pub(super) fn reading(reg: &ScriptRegistration, trusted: &TrustedScripts) -> Reading {
    let fallback = Path::new(&reg.path)
        .file_stem()
        .map_or_else(|| reg.path.clone(), |n| n.to_string_lossy().into_owned());
    let script = match scripts::read(reg, trusted) {
        Ok(script) => script,
        Err(reason) => {
            return Reading {
                sha256: reg.sha256.clone(),
                triggers: None,
                github: Vec::new(),
                blocked: Some(reason),
                needs_event: None,
                events: Vec::new(),
                repo: None,
                prompt: String::new(),
                name: fallback,
                harness: String::new(),
                safe_outputs: false,
            };
        }
    };
    let parsed = scripts::triggers(&script);
    let invalid = parsed.iter().find_map(|t| match t {
        AnyTrigger::Cron(t) => t.timing.as_ref().err().cloned(),
        AnyTrigger::Github(t) => t.as_ref().err().cloned(),
        // An event trigger that cannot be used leaves the others alone.
        AnyTrigger::Event(_) => None,
    });
    let blocked = if parsed.is_empty() {
        Some("the script has no triggers".to_owned())
    } else {
        invalid
            .map(|e| format!("the script is invalid: {e}"))
            .or_else(|| scripts::script_reason(&script))
    };
    let mut github = Vec::new();
    let mut events = Vec::new();
    let bot = github_triggers::is_bot_home(Path::new(&reg.root));
    let triggers = parsed
        .into_iter()
        .filter_map(|t| match t {
            AnyTrigger::Cron(t) if t.timing.is_ok() => Some(StoredTrigger {
                cron: t.cron,
                timezone: t.timezone,
            }),
            // A GitHub trigger has no due time (#1842): it is polled (#1843).
            AnyTrigger::Github(Ok(t)) if bot => {
                github.push(t);
                None
            }
            AnyTrigger::Event(Ok(t)) => {
                events.push(t);
                None
            }
            _ => None,
        })
        .collect();
    // Asked from git once; a changed remote counts after a switch off and on.
    let repo = (!events.is_empty()).then(|| {
        let known = reg.events.as_ref().map(|e| e.repo());
        known.or_else(|| repo_of(Path::new(&reg.root)))
    });
    let needs_event = scripts::event_reason(&script);
    let name = if script.name.is_empty() {
        fallback
    } else {
        script.name
    };
    let safe_outputs = script.kind == format::Kind::GhAw
        && script.harness == "claude"
        && script.extra.contains_key("safe-outputs");
    Reading {
        safe_outputs,
        sha256: reg.sha256.clone(),
        triggers: Some(triggers),
        github,
        blocked,
        needs_event,
        events,
        repo: repo.flatten(),
        prompt: script.prompt,
        name,
        harness: script.harness,
    }
}

impl ScriptRegistration {
    pub(super) fn running(&self) -> bool {
        self.runs
            .iter()
            .any(|r| r.outcome == ScheduleOutcome::Running)
    }

    pub(super) fn skipped(&mut self, alerts: &mut Alerts, now: u64, reason: &str) {
        let reason = Some(reason.to_owned());
        self.record(alerts, ScheduleOutcome::Skipped, now, reason);
    }

    /// Sets the last result; a failure and a skip also give an alert (#1308).
    pub(super) fn record(
        &mut self,
        alerts: &mut Alerts,
        outcome: ScheduleOutcome,
        at_ms: u64,
        reason: Option<String>,
    ) {
        let key = self.key();
        let subject = Subject {
            key: &key,
            dir: &self.root,
            mode: &self.path,
        };
        alerts.add(subject, outcome, reason.as_deref(), at_ms);
        self.last = Some(ScheduleResult {
            outcome,
            at_ms,
            reason,
        });
    }

    /// Records the end of the run in `terminal_id`; `false` when it is not one of these runs.
    pub(super) fn ended(
        &mut self,
        alerts: &mut Alerts,
        terminal_id: &str,
        exit_code: Option<u32>,
        now: u64,
    ) -> bool {
        let Some(run) = self
            .runs
            .iter_mut()
            .find(|r| r.terminal_id == terminal_id && r.outcome == ScheduleOutcome::Running)
        else {
            return false;
        };
        let (outcome, reason) = outcome_of(exit_code);
        run.outcome = outcome;
        run.exit_code = exit_code;
        run.ended_ms = Some(now);
        self.record(alerts, outcome, now, reason);
        true
    }

    /// Looks at the due times of the registration at `now`; the run to start, if any. `changed`
    /// is set when something to persist changed.
    fn decide(
        &mut self,
        reading: Reading,
        config: &Schedules,
        now: u64,
        busy: bool,
        alerts: &mut Alerts,
        changed: &mut bool,
    ) -> Option<ScriptDue> {
        if let Some(triggers) = &reading.triggers {
            *changed |= self.sync_github(&reading.github);
            if *triggers != self.triggers {
                self.triggers.clone_from(triggers);
                *changed = true;
            }
        }
        let enabled = config.script_enabled(&self.root, &self.path);
        if self.off == enabled {
            // Switched off or on: what was due meanwhile is not caught up.
            self.off = !enabled;
            if enabled {
                self.handled_ms = self.handled_ms.max(now);
            }
            *changed = true;
        }
        if self.off {
            // Nothing is polled, and what happens meanwhile is not caught up.
            *changed |= self.events.take().is_some();
            return None;
        }
        if reading.triggers.is_some() {
            *changed |= self.sync_events(reading.repo.as_ref(), &reading.events);
        }
        let timings: Vec<Timing> = self
            .triggers
            .iter()
            .filter_map(|t| Timing::parse(&t.cron, &t.timezone).ok())
            .collect();
        let oldest = now.saturating_sub(GRACE_MS + 1).max(self.handled_ms);
        let Some(newest) = timings
            .iter()
            .filter_map(|t| t.latest_between(oldest, now))
            .max()
        else {
            // Nothing within the grace time; was something missed before it?
            let missed = timings
                .iter()
                .any(|t| t.next_after(self.handled_ms).is_some_and(|t| t <= now));
            if oldest > self.handled_ms && missed {
                self.handled_ms = oldest;
                let reason = if config.paused {
                    "paused"
                } else {
                    "missed by more than 12 hours"
                };
                self.skipped(alerts, now, reason);
                *changed = true;
            }
            return None;
        };
        self.handled_ms = newest;
        *changed = true;
        if let Some(reason) = self.refusal(&reading, config, now, busy) {
            self.skipped(alerts, now, &reason);
            return None;
        }
        Some(self.due(reading, newest))
    }

    /// Why a run cannot start now.
    pub(super) fn refusal(
        &self,
        reading: &Reading,
        config: &Schedules,
        now: u64,
        busy: bool,
    ) -> Option<String> {
        let today = self.runs_of_the_day(now);
        if config.paused {
            Some("paused".to_owned())
        } else if reading.blocked.is_some() {
            reading.blocked.clone()
        } else if reading.needs_event.is_some() {
            reading.needs_event.clone()
        } else {
            self.limit_reached(config, today, busy)
        }
    }

    /// Why the limits of a triggered run do not let one start now.
    pub(super) fn limit_reached(
        &self,
        config: &Schedules,
        today: usize,
        busy: bool,
    ) -> Option<String> {
        if busy {
            Some("the last run is still running".to_owned())
        } else if today >= config.max_runs_per_day as usize {
            Some("the limit of runs per day is reached".to_owned())
        } else {
            None
        }
    }

    pub(super) fn runs_of_the_day(&self, now: u64) -> usize {
        let day = now.saturating_sub(DAY_MS);
        self.runs.iter().filter(|r| r.started_ms > day).count()
    }

    /// The run of the due time `due_ms`.
    pub(super) fn due(&self, reading: Reading, due_ms: u64) -> ScriptDue {
        ScriptDue {
            root: self.root.clone(),
            path: self.path.clone(),
            sha256: self.sha256.clone(),
            name: reading.name,
            harness: reading.harness,
            safe_outputs: reading.safe_outputs,
            due_ms,
            event: None,
        }
    }
}

/// The result of the runner's exit code (ADR 0019: 0 ok, 3 failed, 4 error, also a needed
/// decision, 5 timeout, 6 refused, 130 and 143 cancelled).
pub(super) fn outcome_of(exit_code: Option<u32>) -> (ScheduleOutcome, Option<String>) {
    let reason = match exit_code {
        Some(0) => return (ScheduleOutcome::Ok, None),
        Some(3) => "the run failed (exit code 3)".to_owned(),
        Some(4) => "the run ended with an error or needs a decision (exit code 4)".to_owned(),
        Some(5) => "the run timed out (exit code 5)".to_owned(),
        Some(6) => "the runner refused the run (exit code 6)".to_owned(),
        Some(code @ (130 | 143)) => format!("the run was cancelled (exit code {code})"),
        Some(code) => format!("exit code {code}"),
        None => "the terminal ended, its exit code is not known".to_owned(),
    };
    (ScheduleOutcome::Failed, Some(reason))
}

impl Shared {
    /// The `agent-scripts` runner: the one a test set, else the one beside the server or on
    /// `PATH` (#1316).
    fn script_runner(&self) -> Result<PathBuf, String> {
        let set = lock(&self.inner).schedules.runner.clone();
        match set {
            Some(runner) => Ok(runner),
            None => poimen_core::script_runner::locate(poimen_protocol::CHANNEL)
                .map_err(|e| e.to_string()),
        }
    }

    /// The script part of a sweep at `now`.
    pub(super) fn sweep_scripts(self: &Arc<Self>, config: &Schedules, now: u64) {
        let registrations: Vec<ScriptRegistration> = lock(&self.inner)
            .schedules
            .scripts
            .values()
            .cloned()
            .collect();
        if registrations.is_empty() {
            return;
        }
        let trusted = self
            .home
            .as_deref()
            .map(trusted_scripts)
            .unwrap_or_default();
        // Read outside the lock.
        let readings: Vec<_> = registrations
            .iter()
            .map(|r| ((r.root.clone(), r.path.clone()), reading(r, &trusted)))
            .collect();
        let mut due = Vec::new();
        {
            let mut guard = lock(&self.inner);
            let inner = &mut *guard;
            if inner.schedules.halted {
                return;
            }
            let state = &mut inner.schedules;
            let mut changed = false;
            for (key, reading) in readings {
                let Some(reg) = state.scripts.get_mut(&key) else {
                    continue;
                };
                // Registered again with another hash meanwhile: the next sweep reads that.
                if reg.sha256 != reading.sha256 {
                    continue;
                }
                if self.clock_went_back(reg.handled_ms, now, || reg.key()) {
                    reg.handled_ms = now;
                    changed = true;
                }
                let busy = state.starting.contains(&reg.key()) || reg.running();
                if let Some(d) =
                    reg.decide(reading, config, now, busy, &mut state.alerts, &mut changed)
                {
                    state.starting.insert(d.key());
                    due.push(d);
                }
            }
            // The handled due times are on disk before anything starts.
            if changed && !self.persist(inner) {
                let state = &mut inner.schedules;
                for d in due.drain(..) {
                    state.starting.remove(&d.key());
                    if let Some(reg) = state.scripts.get_mut(&(d.root, d.path)) {
                        let reason = "server.json could not be written";
                        reg.skipped(&mut state.alerts, now, reason);
                    }
                }
            }
        }
        for d in due {
            let shared = Arc::clone(self);
            thread::spawn(move || shared.run_script(d));
        }
    }

    /// Starts a due script run, and records why when it does not start.
    pub(super) fn run_script(self: &Arc<Self>, due: ScriptDue) {
        let started = match self.script_gate(&due) {
            Err(reason) => Err((ScheduleOutcome::Skipped, reason)),
            Ok(()) => self
                .start_script(&due)
                .map_err(|e| (ScheduleOutcome::Failed, e)),
        };
        let Err((outcome, reason)) = started else {
            return;
        };
        self.log(
            "scheduler",
            &format!("script {} in {} did not run: {reason}", due.path, due.root),
        );
        let now = self.clock_ms();
        let mut inner = lock(&self.inner);
        let state = &mut inner.schedules;
        state.starting.remove(&due.key());
        if let Some(reg) = state.scripts.get_mut(&(due.root.clone(), due.path.clone())) {
            reg.record(&mut state.alerts, outcome, now, Some(reason));
        }
        self.persist(&inner);
    }

    /// The start gate of a Claude, Copilot or Codex script (#1510); a run sets no account, so it is the
    /// default one.
    fn script_gate(&self, due: &ScriptDue) -> Result<(), String> {
        let Some(agent) = limit_gate::gated_agent(&due.harness) else {
            return Ok(());
        };
        let what = format!("script {} in {}", due.path, due.root);
        self.start_gate(agent, DEFAULT_ACCOUNT, &what)
    }

    /// The space of `root`; without one it is created empty, so that no layout pane starts
    /// anything unwatched (ADR 0020 "Where").
    fn script_space(self: &Arc<Self>, root: &str) -> Result<String, String> {
        let _one = SPACES.lock().unwrap_or_else(|e| e.into_inner());
        let mut inner = lock(&self.inner);
        let spaces = &inner.layout.spaces;
        let found = spaces
            .iter()
            .find(|s| s.cwd == root)
            .or_else(|| spaces.iter().find(|s| same_place(&s.cwd, root)));
        if let Some(space) = found {
            return Ok(space.id.clone());
        }
        if inner.schedules.halted {
            return Err("the server is shutting down".into());
        }
        let name = Path::new(root)
            .file_name()
            .map_or_else(|| root.to_owned(), |n| n.to_string_lossy().into_owned());
        let space = Space {
            id: self.new_id("s"),
            name,
            cwd: root.to_owned(),
            ..Space::default()
        };
        inner.layout.spaces.push(space.clone());
        self.persist(&inner);
        drop(inner);
        let id = space.id.clone();
        self.publish(Event::SpaceCreated { space });
        Ok(id)
    }

    /// Writes the event of a run to a private file beside `server.json`; `script-run` removes it
    /// once read.
    fn event_file(&self, event: &ScriptEvent) -> Result<PathBuf, String> {
        let failed = |e: std::io::Error| format!("the event of the run cannot be written: {e}");
        let dir = self.state_file.with_file_name("script-events");
        let _writing = crate::sealed::writing(&dir).map_err(failed)?;
        std::fs::create_dir_all(&dir).map_err(failed)?;
        let file = dir.join(format!("{}.json", self.new_id("event")));
        let json = serde_json::to_vec(event).map_err(|e| e.to_string())?;
        store::write_private(&file, &json).map_err(failed)?;
        Ok(file)
    }

    /// The command of a run: the runner, or `poimen-server script-run` for an event, which it
    /// takes, or for a workflow with `safe-outputs`, whose tools only it gives (#2200).
    fn run_command(&self, due: &ScriptDue) -> Result<(Vec<String>, Option<PathBuf>), String> {
        let (program, verb) = if due.event.is_some() || due.safe_outputs {
            let set = lock(&self.inner).schedules.runner.clone();
            let program = match set {
                Some(fake) => fake,
                None => std::env::current_exe().map_err(|e| e.to_string())?,
            };
            (program, "script-run")
        } else {
            (self.script_runner()?, "run")
        };
        let event = due.event.as_ref().map(|e| self.event_file(e)).transpose()?;
        let file = Path::new(&due.root).join(&due.path);
        let mut command = vec![
            program.to_string_lossy().into_owned(),
            verb.to_owned(),
            file.to_string_lossy().into_owned(),
            format!("--expect-sha256={}", due.sha256),
            "--triggered".to_owned(),
            format!("--dir={}", due.root),
        ];
        let arg = |f: &PathBuf| format!("--event-file={}", f.to_string_lossy());
        command.extend(event.as_ref().map(arg));
        Ok((command, event))
    }

    /// Starts the runner as the process of a new terminal in its own tab of the root's space.
    fn start_script(self: &Arc<Self>, due: &ScriptDue) -> Result<(), String> {
        if !Path::new(&due.root).is_dir() {
            return Err(format!("{} is not a directory", due.root));
        }
        let space_id = self.script_space(&due.root)?;
        let (mut command, event) = self.run_command(due)?;
        let now = self.clock_ms();
        // Read before the lock: the first read asks the login shell.
        let mut env = vec![("PATH".to_owned(), gui_path::child_path())];
        if due.safe_outputs {
            command.push(format!("--run={now}-{}", self.new_id("run")));
            // Without `--safe-mode` (see `script_run.rs`), memory files stay off by these.
            for off in [
                "CLAUDE_CODE_DISABLE_CLAUDE_MDS",
                "CLAUDE_CODE_DISABLE_AUTO_MEMORY",
            ] {
                env.push((off.to_owned(), "1".to_owned()));
            }
        }
        let sandboxed = self.sandboxed(due, &command, &env[0].1, event.as_deref());
        let inner = lock(&self.inner);
        if inner.schedules.halted {
            return Err("the server is shutting down".into());
        }
        // The lock it gives back is held until the run is recorded, so its exit cannot come first.
        let (mut inner, terminal) = start_terminal(
            self,
            inner,
            TerminalCreate {
                space_id,
                name: Some(due.name.clone()),
                cwd: Some(due.root.clone()),
                command: Some(command),
                env: env.into_iter().collect(),
                placement: Some(Placement::Panel),
                ..TerminalCreate::default()
            },
            sandboxed.as_ref(),
            |_| Ok(()),
        )
        .map_err(|(_, message)| {
            // Nothing reads them: the sandbox settings and the text of the item do not stay.
            self.drop_wrapped(sandboxed.as_ref());
            if let Some(file) = &event {
                let _ = std::fs::remove_file(file);
            }
            message
        })?;
        let dir = self.sandbox_dir();
        let state = &mut inner.schedules;
        state.sandboxes.keep(&terminal.id, sandboxed, &dir);
        state.starting.remove(&due.key());
        if let Some(reg) = state.scripts.get_mut(&(due.root.clone(), due.path.clone())) {
            reg.runs.push(ScheduleRun {
                terminal_id: terminal.id.clone(),
                due_ms: due.due_ms,
                started_ms: now,
                ended_ms: None,
                exit_code: None,
                outcome: ScheduleOutcome::Running,
            });
            let over = reg.runs.len().saturating_sub(KEEP_RUNS);
            reg.runs.drain(..over);
            reg.record(&mut state.alerts, ScheduleOutcome::Running, now, None);
        }
        let events = inner
            .layout
            .add_tab(
                &terminal.space_id,
                self.new_id("tab"),
                terminal.name.clone(),
                &terminal.id,
            )
            .map_err(|(_, message)| message)?;
        self.apply(&inner, events);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exit_codes_of_the_runner_give_the_result() {
        let reason = |code| outcome_of(Some(code)).1.unwrap();
        assert_eq!(outcome_of(Some(0)), (ScheduleOutcome::Ok, None));
        assert_eq!(outcome_of(Some(3)).0, ScheduleOutcome::Failed);
        assert_eq!(reason(3), "the run failed (exit code 3)");
        assert_eq!(
            reason(4),
            "the run ended with an error or needs a decision (exit code 4)"
        );
        assert_eq!(reason(5), "the run timed out (exit code 5)");
        assert_eq!(reason(6), "the runner refused the run (exit code 6)");
        assert_eq!(reason(130), "the run was cancelled (exit code 130)");
        assert_eq!(reason(143), "the run was cancelled (exit code 143)");
        assert_eq!(reason(2), "exit code 2");
        assert_eq!(
            outcome_of(None),
            (
                ScheduleOutcome::Failed,
                Some("the terminal ended, its exit code is not known".to_owned())
            )
        );
    }
}
