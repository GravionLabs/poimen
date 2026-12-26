//! `wait_any` (#1210, ADR 0018): `wait_agent` over several terminals and runs. It subscribes to
//! the server's events and watches the event directories of the runs before it reads any state, so
//! no change is missed, and it never polls the server. Run files are read with the core
//! `LineTail`.

use super::run_files::{self, Attribution};
use super::runs::{only_keys, optional_text, unknown_run};
use super::{Env, Fail, WAIT_DEFAULT_S, WAIT_MAX_S, report, server_error, status_of};
use notify::{RecursiveMode, Watcher};
use poimen_client::Client;
use poimen_client::agent::{CANCEL_TICK, Watched, holds_done};
use poimen_client::protocol::verify::{Verify, VerifyStatus};
use poimen_client::protocol::{AgentStatus, Event, Terminal};
use poimen_core::agent_events::{self, LineTail, MAX_EVENTS_BYTES, Reducer, RepoRef};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub(super) fn tool() -> Value {
    json!({
        "name": "wait_any",
        "description": "Waits on several targets at once and returns at the first that needs you: an agent of `terminals` that is done, blocked, in error or gone (a `done` whose verify of the reported result still runs does not fire until the verify ends; a closed or exited terminal, also one closed before the wait started, which has a `note`; a terminal started with a command, such as a scripted run from start_shell, that reports no agent status fires only when its process exits, with the `exit_code`, and is `running` until then), or a run of `runs` that is finished or needs you. A run is found by its id among the runs of all repositories; its `repository` is optional. Returns the target that fired with its status, the notification text when blocked, the `report_done` report when there is one with `verify` (`status`, `exit_code`, `tail`, `command` of the check that ran on it), and the state of the other targets (`verify`: `running` or `returned` on a done one that is still being checked). A target already in such a state returns at once. Prefer it over `wait_agent` when you wait on more than one terminal or run (for example one scripted run per repository); use `wait_agent` for a single terminal. A read tool: any space, no confirmation. Uses events, never polls the server.",
        "inputSchema": {"type": "object", "properties": {
            "terminals": {"type": "array", "items": {"type": "string"}, "description": "Terminal ids."},
            "runs": {"type": "array", "items": {"type": "object", "properties": {
                "repository": {"type": "string", "description": "Optional: a directory inside the run's repository, to also read its legacy `.agents/events`."},
                "run": {"type": "string", "description": "Run id."}
            }, "required": ["run"], "additionalProperties": false}, "description": "Runs of the Runs view."},
            "timeout_s": {"type": "number", "description": "Seconds to wait (default 300, at most 3600). On timeout nothing fired: `fired` is null and `timed_out` true."}
        }, "additionalProperties": false},
    })
}

/// One thing that wakes the wait.
enum Msg {
    Event(Box<Result<Event, poimen_client::ClientError>>),
    /// A run file or its directory changed.
    Files,
}

struct TerminalTarget {
    id: String,
    status: AgentStatus,
    message: Option<String>,
    /// Started with a command: without an agent status it is waited for until it exits.
    from_command: bool,
    /// The command runs and reports no agent status.
    running: bool,
    exit_code: Option<u32>,
    /// The status of a verify that keeps a `done` from firing ([`holds_done`]).
    verifying: Option<VerifyStatus>,
    /// The server listed no terminal with this id when the wait started.
    unlisted: bool,
}

/// A run to wait for: where it may be and what was read of it.
pub(super) struct RunTarget {
    pub(super) repository: Option<String>,
    repo: Option<RepoRef>,
    pub(super) run: String,
    shared: Option<PathBuf>,
    /// The legacy directory of `repo`, when it is read.
    legacy: Option<PathBuf>,
    /// The files read so far, the shared one first.
    pub(super) files: Vec<RunFile>,
    reducer: Reducer,
}

pub(super) struct RunFile {
    path: PathBuf,
    tail: LineTail,
    pub(super) events: Vec<Value>,
}

impl RunTarget {
    /// Reads what the files of the run gained; the run is folded again when anything changed.
    pub(super) fn refresh(&mut self, attribution: &mut Attribution) {
        let paths = run_files::files_of(
            self.shared.as_deref(),
            self.legacy.as_deref(),
            self.repo.as_ref(),
            &self.run,
            attribution,
        );
        // A removed file keeps what was read of it.
        if paths.is_empty() {
            return;
        }
        let mut before = std::mem::take(&mut self.files);
        let mut changed = false;
        for path in paths {
            let mut file = match before.iter().position(|f| f.path == path) {
                Some(at) => before.swap_remove(at),
                None => RunFile {
                    path,
                    tail: LineTail::default(),
                    events: Vec::new(),
                },
            };
            let len = std::fs::metadata(&file.path)
                .map(|m| m.len())
                .ok()
                .filter(|len| *len <= MAX_EVENTS_BYTES);
            let tailed = len
                .and_then(|len| file.tail.read(&file.path, len).ok())
                .unwrap_or_default();
            if tailed.reset {
                file.events.clear();
            }
            changed |= tailed.reset || !tailed.lines.is_empty();
            file.events
                .extend(run_files::parse(tailed.lines.iter().map(String::as_str)));
            self.files.push(file);
        }
        if changed || !before.is_empty() {
            let merged = run_files::merge(self.files.iter().map(|f| f.events.as_slice()));
            self.reducer = run_files::fold(&merged);
        }
    }

    /// `finished` or `needs-you` when the run is in a state that ends the wait; else `running`
    /// (or `abandoned`).
    fn status(&self) -> &'static str {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        match self.reducer.snapshot(now, &agent_events::pid_alive) {
            Some(r) if r.state.status == "finished" => "finished",
            Some(r) if r.state.needs_you => "needs-you",
            Some(r) if r.state.status == "abandoned" => "abandoned",
            _ => "running",
        }
    }

    fn json(&self) -> Value {
        let status = self.status();
        let mut v = json!({"type": "run", "run": self.run, "status": status});
        if let (Some(repository), Some(o)) = (&self.repository, v.as_object_mut()) {
            o.insert("repository".into(), json!(repository));
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        if let (Some(r), Some(o)) = (
            self.reducer.snapshot(now, &agent_events::pid_alive),
            v.as_object_mut(),
        ) {
            if let Some(outcome) = r.state.outcome {
                o.insert("outcome".into(), json!(outcome));
            }
            if let Some(reason) = r.state.reason {
                o.insert("reason".into(), json!(reason));
            }
            let texts: Vec<_> = r
                .state
                .attentions
                .iter()
                .filter(|a| a.needs_you)
                .map(|a| a.text.clone().unwrap_or_else(|| a.reason.clone()))
                .collect();
            if status == "needs-you" && !texts.is_empty() {
                o.insert("attentions".into(), json!(texts));
            }
        }
        v
    }
}

fn is_final(status: AgentStatus) -> bool {
    super::is_final(status)
}

fn open_verify(verify: &Verify) -> Option<VerifyStatus> {
    holds_done(verify).then_some(verify.status)
}

impl TerminalTarget {
    /// The terminal closed or its process exited.
    /// The state as `listed` has it now, for a wait that subscribed again.
    fn reread(&mut self, listed: Option<&Terminal>) {
        let Some(t) = listed else {
            // Gone since the wait last saw it; one that was gone before stays as it is.
            if !self.unlisted && (self.running || self.status != AgentStatus::Gone) {
                self.end(None);
            }
            return;
        };
        let seen = Watched::of_command_terminal(t);
        self.status = seen.status;
        self.running = seen.running;
        self.exit_code = seen.exit_code;
        self.message = seen.message;
        self.verifying = t.verify.as_ref().and_then(open_verify);
    }

    /// Whether the wait ends on this target.
    fn fires(&self) -> bool {
        let held = self.status == AgentStatus::Done && self.verifying.is_some();
        !self.running && is_final(self.status) && !held
    }

    fn end(&mut self, exit_code: Option<u32>) {
        self.status = AgentStatus::Gone;
        self.message = None;
        self.running = false;
        self.exit_code = exit_code.or(self.exit_code);
    }

    fn json(&self) -> Value {
        let status = status_of(self.status, self.running);
        let mut v = json!({"type": "terminal", "terminal": self.id, "status": status});
        if let (Some(m), Some(o)) = (
            self.message
                .as_ref()
                .filter(|_| self.status == AgentStatus::Blocked),
            v.as_object_mut(),
        ) {
            o.insert("message".into(), json!(m));
        }
        if let (Some(code), Some(o)) = (self.exit_code, v.as_object_mut()) {
            o.insert("exit_code".into(), json!(code));
        }
        if let (Some(verify), Some(o)) = (
            self.verifying.filter(|_| self.status == AgentStatus::Done),
            v.as_object_mut(),
        ) {
            o.insert("verify".into(), json!(verify));
        }
        if let Some(o) = v.as_object_mut().filter(|_| self.unlisted) {
            o.insert(
                "note".into(),
                json!("no terminal with this id: it was closed already or never existed"),
            );
        }
        v
    }
}

/// Whether `id` has the shape of an id the server gives a terminal (`t` and a number).
fn is_terminal_id(id: &str) -> bool {
    id.strip_prefix('t')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn string_list(args: &Value, key: &str) -> Result<Vec<String>, Fail> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|i| {
                i.as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned)
                    .ok_or_else(|| Fail::Tool(format!("`{key}` holds terminal ids (strings)")))
            })
            .collect(),
        Some(_) => Err(Fail::Tool(format!("`{key}` must be an array"))),
    }
}

fn run_specs(args: &Value) -> Result<Vec<(Option<String>, String)>, Fail> {
    let bad = || Fail::Tool("`runs` holds objects `{run, repository?}`".into());
    match args.get("runs") {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|i| {
                only_keys(i, &["repository", "run"])?;
                let run = i
                    .get("run")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(bad)?;
                let repository = optional_text(i, "repository")?.map(str::to_owned);
                Ok((repository, run.to_owned()))
            })
            .collect(),
        Some(_) => Err(Fail::Tool("`runs` must be an array".into())),
    }
}

/// The targets of `specs` and the directories to watch for them. The shared directory is made
/// when it is missing, so it can be watched; a legacy directory is read only when it exists.
pub(super) fn run_targets(
    shared: Option<&Path>,
    specs: Vec<(Option<String>, String)>,
) -> Result<(Vec<RunTarget>, Vec<PathBuf>), Fail> {
    let mut targets = Vec::new();
    let mut dirs: Vec<PathBuf> = Vec::new();
    for (repository, run) in specs {
        let repo = repository
            .as_deref()
            .map(run_files::repository)
            .transpose()
            .map_err(Fail::Tool)?;
        if repo.is_none() && shared.is_none() {
            return Err(Fail::Tool(run_files::NO_SHARED.into()));
        }
        let legacy = repo
            .as_ref()
            .map(|r| agent_events::legacy_dir(&r.common))
            .filter(|d| d.is_dir());
        if let Some(shared) = shared {
            std::fs::create_dir_all(shared)
                .map_err(|e| Fail::Tool(format!("cannot watch the runs: {e}")))?;
        }
        for dir in shared.into_iter().chain(legacy.as_deref()) {
            if !dirs.iter().any(|d| d == dir) {
                dirs.push(dir.to_path_buf());
            }
        }
        targets.push(RunTarget {
            repository,
            repo,
            run,
            shared: shared.map(Path::to_path_buf),
            legacy,
            files: Vec::new(),
            reducer: Reducer::new(),
        });
    }
    Ok((targets, dirs))
}

/// Watches `dirs` and calls `changed` for every change in them; `None` when there is nothing to
/// watch. Shared with the events of `events/stream`.
pub(super) fn watch_dirs(
    dirs: &[PathBuf],
    changed: impl Fn() + Send + 'static,
) -> Result<Option<notify::RecommendedWatcher>, Fail> {
    if dirs.is_empty() {
        return Ok(None);
    }
    let fail = |e: notify::Error| Fail::Tool(format!("cannot watch the runs: {e}"));
    let mut w = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
        if e.is_ok() {
            changed();
        }
    })
    .map_err(fail)?;
    for dir in dirs {
        w.watch(dir, RecursiveMode::NonRecursive).map_err(fail)?;
    }
    Ok(Some(w))
}

/// `wait_any {terminals?, runs?, timeout_s?}`. A set `cancel` ends it with an error.
pub(super) fn wait_any(
    client: &Client,
    env: &Env,
    args: &Value,
    cancel: &AtomicBool,
) -> Result<Value, Fail> {
    only_keys(args, &["terminals", "runs", "timeout_s"])?;
    let mut ids = string_list(args, "terminals")?;
    let mut seen = std::collections::HashSet::new();
    ids.retain(|id| seen.insert(id.clone()));
    let specs = run_specs(args)?;
    if ids.is_empty() && specs.is_empty() {
        return Err(Fail::Tool(
            "give at least one of `terminals` and `runs`".into(),
        ));
    }
    let seconds = args
        .get("timeout_s")
        .and_then(Value::as_f64)
        .filter(|s| s.is_finite() && *s >= 0.0)
        .unwrap_or(WAIT_DEFAULT_S)
        .min(WAIT_MAX_S);
    let deadline = Instant::now() + Duration::from_secs_f64(seconds);

    // Ends the subscription, and with it the reader thread, however the wait returns. Declared
    // before the channel, so the receiver is gone first.
    let mut _subscription = None;
    // Subscribe and watch first, read the state after.
    let (tx, rx) = mpsc::channel();
    let shared = env.events_dir.as_deref();
    let (mut runs, dirs) = run_targets(shared, specs)?;
    let notifier = tx.clone();
    let watcher = watch_dirs(&dirs, move || {
        let _ = notifier.send(Msg::Files);
    })?;
    let mut attribution = Attribution::default();
    for r in &mut runs {
        r.refresh(&mut attribution);
        if r.files.is_empty() {
            return Err(unknown_run(shared, r.repository.as_deref(), &r.run));
        }
    }
    let mut terminals: Vec<TerminalTarget> = Vec::new();
    // The stream moves into its thread only when the wait blocks; a poll with `timeout_s` 0 starts
    // none (#1301).
    let mut pending = None;
    if !ids.is_empty() {
        let stream = client.subscribe().map_err(server_error)?;
        _subscription = Some(stream.close_on_drop());
        pending = Some(stream);
        let listed = client.list_terminals(None).map_err(server_error)?;
        for id in &ids {
            // A terminal that is not listed is gone: poimen closes those of a finished worker
            // itself (#1556), so a wait may start after that.
            let t = listed.iter().find(|t| &t.id == id);
            if t.is_none() && !is_terminal_id(id) {
                return Err(Fail::Tool(format!("terminal {id} not found")));
            }
            let seen = t.map(Watched::of_command_terminal);
            terminals.push(TerminalTarget {
                id: id.clone(),
                status: seen.as_ref().map_or(AgentStatus::Gone, |s| s.status),
                from_command: t.is_some_and(|t| t.from_command),
                running: seen.as_ref().is_some_and(|s| s.running),
                exit_code: seen.as_ref().and_then(|s| s.exit_code),
                message: seen.and_then(|s| s.message),
                verifying: t.and_then(|t| t.verify.as_ref()).and_then(open_verify),
                unlisted: t.is_none(),
            });
        }
    }

    let fired = loop {
        for r in &mut runs {
            r.refresh(&mut attribution);
        }
        let hit = terminals
            .iter()
            .position(TerminalTarget::fires)
            .map(|i| (true, i))
            .or_else(|| {
                runs.iter()
                    .position(|r| matches!(r.status(), "finished" | "needs-you"))
                    .map(|i| (false, i))
            });
        if let Some(hit) = hit {
            break Some(hit);
        }
        if let Some(stream) = pending.take() {
            if Instant::now() >= deadline {
                break None;
            }
            let events = tx.clone();
            stream.forward(move |event| events.send(Msg::Event(Box::new(event))).is_ok());
        }
        let msg = loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Fail::Tool("the wait was cancelled".into()));
            }
            let left = deadline.saturating_duration_since(Instant::now());
            match rx.recv_timeout(left.min(CANCEL_TICK)) {
                Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => {}
                msg => break msg,
            }
        };
        match msg {
            Ok(Msg::Files) => {}
            Ok(Msg::Event(result)) => match *result {
                // The server ended the subscription (it fell behind, #2528) or is gone:
                // subscribe again, then read the state, so that no change is missed.
                Err(e) => {
                    let stream = client.resubscribe(e).map_err(server_error)?;
                    _subscription = Some(stream.close_on_drop());
                    pending = Some(stream);
                    let listed = client.list_terminals(None).map_err(server_error)?;
                    for t in &mut terminals {
                        t.reread(listed.iter().find(|l| l.id == t.id));
                    }
                }
                Ok(event) => match event {
                    Event::AgentStatusChanged {
                        terminal_id,
                        status,
                        message,
                        ..
                    } => {
                        if let Some(t) = terminals.iter_mut().find(|t| t.id == terminal_id) {
                            t.status = status;
                            t.message = message;
                            // The agent ended, its command may still run.
                            t.running = t.from_command && status == AgentStatus::Gone;
                        }
                    }
                    Event::TerminalVerifyChanged {
                        terminal_id,
                        verify,
                    } => {
                        if let Some(t) = terminals.iter_mut().find(|t| t.id == terminal_id) {
                            t.verifying = open_verify(&verify);
                        }
                    }
                    Event::TerminalClosed { terminal_id, .. } => {
                        if let Some(t) = terminals.iter_mut().find(|t| t.id == terminal_id) {
                            t.end(None);
                        }
                    }
                    Event::TerminalExited {
                        terminal_id,
                        exit_code,
                    } => {
                        if let Some(t) = terminals.iter_mut().find(|t| t.id == terminal_id) {
                            t.end(exit_code);
                        }
                    }
                    _ => {}
                },
            },
            Err(mpsc::RecvTimeoutError::Timeout) => break None,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(Fail::Tool("the event stream ended".into()));
            }
        }
    };
    drop(watcher);

    let mut others: Vec<Value> = Vec::new();
    let mut fired_json = Value::Null;
    for (i, t) in terminals.iter().enumerate() {
        let mut v = t.json();
        if fired == Some((true, i)) {
            fired_json = report::with_report(client, v);
        } else {
            if let Some(o) = v.as_object_mut() {
                o.remove("message");
            }
            others.push(v);
        }
    }
    for (i, r) in runs.iter().enumerate() {
        if fired == Some((false, i)) {
            fired_json = r.json();
        } else {
            others.push(r.json());
        }
    }
    Ok(json!({"fired": fired_json, "others": others, "timed_out": fired.is_none()}))
}
