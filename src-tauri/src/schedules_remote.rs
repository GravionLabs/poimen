//! Scheduled runs of agent scripts on a machine (#1599, ADR 0020 "Remote machines"). The local
//! `poimen-server` holds the schedule and sends each due time as `schedule.due` (#1359); this app,
//! when it is connected to the machine, claims it (`schedule.claim`), starts
//! `agent-scripts run <root>/<path> --expect-sha256=<hash> --triggered --dir=<root>` as a terminal
//! of the machine (argv, no shell) and reports `schedule.started` and `schedule.ended`. The
//! machine's own server keeps no schedule and has no timer for scripts.
//!
//! A run whose end this app did not see (the connection dropped while it ran) is read again when
//! the machine is connected again: its terminal there tells the exit code, a terminal that is gone
//! ends it without one. Until then the runner's lock on the machine refuses an overlapping run, and
//! the claim keeps the local server from handing out the next due time. The claims are kept in a
//! private file, so an app restart reads them again too. A start that failed is kept there as well
//! until its `schedule.ended` arrived, and reported again every minute. The local server gives up a claim that stays without an end;
//! `not_found` for a report then ends following the run.
//!
//! The registrations follow the schedule consent of `trustedScripts` under `<machine>::<root>`
//! (#1357): a consented script whose content on the machine is the consented one is registered
//! with `machine` and the triggers of that read; any other registration of the machine is removed.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use agent_scripts::{format, harness};
use poimen_client::ClientError;
use poimen_client::protocol::{
    ErrorCode, ScheduleClaim, ScheduleClaimed, ScheduleEnded, ScheduleList, ScheduleRegister,
    ScheduleStarted, ScheduleTrigger, ScheduleUnregister, ScriptReadResult, TerminalStatus,
};
use poimen_core::github_triggers;
use poimen_core::script_trust::{TrustedScripts, machine_root};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::backend::{BackendEvent, ServerBackend};
use crate::scripts::schedule::{ScheduleAsk, schedule_ask};
use tauri::{AppHandle, Manager};

#[path = "schedules_remote_retry.rs"]
mod retry;
pub use retry::start_retries;

/// A due time of `schedule.due`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Due {
    pub machine: String,
    pub root: String,
    pub path: String,
    pub sha256: String,
    pub due_ms: u64,
}

/// The requests to the local server about a machine's schedules.
pub trait LocalServer {
    fn claim(&self, claim: &ScheduleClaim) -> Result<ScheduleClaimed, ClientError>;
    fn started(&self, started: &ScheduleStarted) -> Result<(), ClientError>;
    fn ended(&self, ended: &ScheduleEnded) -> Result<(), ClientError>;
    /// The scripts of `machine` registered now, as root and path.
    fn registered(&self, machine: &str) -> Result<Vec<(String, String)>, ClientError>;
    fn register(&self, register: &ScheduleRegister) -> Result<(), ClientError>;
    fn unregister(&self, unregister: &ScheduleUnregister) -> Result<(), ClientError>;
}

/// What became of a run's terminal on the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    Running,
    /// `None`: ended by a signal.
    Exited(Option<u32>),
    /// Closed, or never known to the machine's server.
    Gone,
}

/// The requests to the server of a connected machine.
pub trait MachineSide {
    /// The space whose directory is `root`, created when there is none.
    fn space(&self, root: &str) -> Result<String, String>;
    /// `scripts.read` of the script `path` below `root`.
    fn read(&self, root: &str, path: &str) -> Result<ScriptReadResult, String>;
    /// A new terminal in `space` that runs `argv` in `cwd`; its id on the machine.
    fn start(&self, space: &str, cwd: &str, name: &str, argv: &[String]) -> Result<String, String>;
    fn state(&self, terminal_id: &str) -> Result<RunState, String>;
}

/// A claimed run this app started, or failed to start, and has not reported the end of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tracked {
    pub claim: String,
    pub machine: String,
    pub root: String,
    pub path: String,
    /// The run's terminal on the machine; empty when the start failed.
    pub terminal_id: String,
    /// `schedule.started` reached the local server.
    pub reported: bool,
    /// Why the run did not start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
}

/// What [`RemoteSchedules::on_due`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DueOutcome {
    /// The machine is not connected here: nothing was claimed, another app may take it.
    NotConnected,
    /// This app still follows a run of the script.
    Busy,
    /// The claim was refused or failed; the reason.
    NotClaimed(String),
    /// Claimed, but the run could not start; reported as ended with the reason.
    NotStarted(String),
    /// The run's terminal on the machine.
    Started(String),
}

/// The runs this app follows.
#[derive(Debug, Default)]
pub struct RemoteSchedules {
    runs: Mutex<Vec<Tracked>>,
    /// Where the runs are kept across a restart of the app; `None` keeps them in memory.
    file: Option<PathBuf>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A path of the machine: `root` and a `/` separated path below it.
fn on_machine(root: &str, relative: &str) -> String {
    format!("{}/{relative}", root.trim_end_matches('/'))
}

/// The arguments of a triggered run (ADR 0020), as the local scheduler builds them.
pub fn triggered_argv(runner: &str, root: &str, path: &str, sha256: &str) -> Vec<String> {
    vec![
        runner.to_owned(),
        "run".to_owned(),
        on_machine(root, path),
        format!("--expect-sha256={sha256}"),
        "--triggered".to_owned(),
        format!("--dir={root}"),
    ]
}

/// The claim is unknown to the local server: nothing is left to report.
fn claim_gone(e: &ClientError) -> bool {
    matches!(
        e,
        ClientError::Server {
            code: ErrorCode::NotFound,
            ..
        }
    )
}

impl RemoteSchedules {
    /// Follows the runs in `file` and keeps them there (mode 0600).
    pub fn with_file(file: PathBuf) -> Self {
        let runs = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            runs: Mutex::new(runs),
            file: Some(file),
        }
    }

    #[cfg(test)]
    pub fn runs(&self) -> Vec<Tracked> {
        lock(&self.runs).clone()
    }

    fn save(&self, runs: &[Tracked]) {
        let Some(file) = &self.file else { return };
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text = serde_json::to_vec(runs).unwrap_or_default();
        let tmp = file.with_extension("tmp");
        if write_private(&tmp, &text).is_ok() {
            let _ = std::fs::rename(&tmp, file);
        }
    }

    fn change(&self, f: impl FnOnce(&mut Vec<Tracked>)) {
        let mut runs = lock(&self.runs);
        f(&mut runs);
        self.save(&runs);
    }

    /// A due time of `schedule.due`: claims it when `machine` (the connected machine of the due
    /// time) is given, starts the run there and reports it. A run of the script this app still
    /// follows is looked at first: what is left to report of it is reported.
    pub fn on_due(
        &self,
        local: &dyn LocalServer,
        machine: Option<&dyn MachineSide>,
        due: &Due,
    ) -> DueOutcome {
        let same =
            |t: &Tracked| t.machine == due.machine && t.root == due.root && t.path == due.path;
        let followed: Vec<Tracked> = lock(&self.runs)
            .iter()
            .filter(|r| same(r))
            .cloned()
            .collect();
        for run in &followed {
            self.check(local, machine, run);
        }
        let Some(side) = machine else {
            return DueOutcome::NotConnected;
        };
        if lock(&self.runs).iter().any(same) {
            return DueOutcome::Busy;
        }
        let claimed = match local.claim(&ScheduleClaim {
            machine: due.machine.clone(),
            root: due.root.clone(),
            path: due.path.clone(),
            due_ms: due.due_ms,
        }) {
            Ok(c) => c,
            Err(e) => return DueOutcome::NotClaimed(e.to_string()),
        };
        let (true, Some(claim)) = (claimed.claimed, claimed.claim) else {
            return DueOutcome::NotClaimed(claimed.reason.unwrap_or_else(|| "refused".into()));
        };
        let sha256 = claimed.sha256.unwrap_or_else(|| due.sha256.clone());
        let started = start(side, due, &sha256);
        let run = Tracked {
            claim,
            machine: due.machine.clone(),
            root: due.root.clone(),
            path: due.path.clone(),
            terminal_id: started.clone().unwrap_or_default(),
            reported: false,
            failed: started.clone().err(),
        };
        // Kept before the report: an end seen meanwhile, or a restart, still finds the run.
        self.change(|runs| runs.push(run.clone()));
        match started {
            Ok(terminal_id) => {
                self.report_start(local, &run);
                DueOutcome::Started(terminal_id)
            }
            Err(reason) => {
                self.report_end(local, &run, None, Some(reason.clone()));
                DueOutcome::NotStarted(reason)
            }
        }
    }

    /// Reports the end of the run in the terminal `terminal_id` of `machine`, when it is one.
    pub fn on_exit(
        &self,
        local: &dyn LocalServer,
        machine: &str,
        terminal_id: &str,
        exit_code: Option<u32>,
    ) {
        let run = lock(&self.runs)
            .iter()
            .find(|r| r.failed.is_none() && r.machine == machine && r.terminal_id == terminal_id)
            .cloned();
        if let Some(run) = run {
            self.report_end(local, &run, exit_code, None);
        }
    }

    fn forget(&self, claim: &str) {
        self.change(|runs| runs.retain(|r| r.claim != claim));
    }

    /// Reports the start of `run`, again when it was reported before: a claim the local server
    /// gave up is not followed any more.
    fn report_start(&self, local: &dyn LocalServer, run: &Tracked) {
        match local.started(&ScheduleStarted {
            claim: run.claim.clone(),
            terminal_id: run.terminal_id.clone(),
        }) {
            Ok(()) => self.change(|runs| {
                if let Some(r) = runs.iter_mut().find(|r| r.claim == run.claim) {
                    r.reported = true;
                }
            }),
            Err(e) if claim_gone(&e) => self.forget(&run.claim),
            Err(e) => eprintln!("poimen: schedule.started of {} failed: {e}", run.path),
        }
    }

    fn report_end(
        &self,
        local: &dyn LocalServer,
        run: &Tracked,
        exit_code: Option<u32>,
        reason: Option<String>,
    ) {
        if !run.reported && run.failed.is_none() {
            self.report_start(local, run);
        }
        match local.ended(&ScheduleEnded {
            claim: run.claim.clone(),
            exit_code,
            reason,
        }) {
            Ok(()) => self.forget(&run.claim),
            Err(e) if claim_gone(&e) => self.forget(&run.claim),
            // Kept while the local server cannot be reached: the next check reports it.
            Err(e) => eprintln!("poimen: schedule.ended of {} failed: {e}", run.path),
        }
    }

    /// Reports what is known of a followed run: a failed start, or the start and the end its
    /// terminal on the machine tells.
    fn check(&self, local: &dyn LocalServer, side: Option<&dyn MachineSide>, run: &Tracked) {
        if let Some(reason) = &run.failed {
            self.report_end(local, run, None, Some(reason.clone()));
            return;
        }
        let Some(side) = side else { return };
        match side.state(&run.terminal_id) {
            Ok(RunState::Running) => self.report_start(local, run),
            Ok(RunState::Exited(code)) => self.report_end(local, run, code, None),
            Ok(RunState::Gone) => self.report_end(
                local,
                run,
                None,
                Some("the run's terminal is gone on the machine; its end is not known".into()),
            ),
            // Read again at the next connection or due time.
            Err(_) => {}
        }
    }

    /// Reports the failed starts that did not arrive. The local server still holds their claims,
    /// so it sends no due time that would lead to them.
    pub fn retry_failed(&self, local: &dyn LocalServer) {
        let failed: Vec<Tracked> = lock(&self.runs)
            .iter()
            .filter(|r| r.failed.is_some())
            .cloned()
            .collect();
        for run in failed {
            self.check(local, None, &run);
        }
    }

    /// After a (re)connection of `machine`: reads the runs of the machine whose end was not seen
    /// and reports those that ended meanwhile, and the failed starts not reported yet.
    pub fn recover(&self, local: &dyn LocalServer, machine: &str, side: &dyn MachineSide) {
        let runs: Vec<Tracked> = lock(&self.runs)
            .iter()
            .filter(|r| r.machine == machine)
            .cloned()
            .collect();
        for run in runs {
            self.check(local, Some(side), &run);
        }
    }
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes)
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)
}

/// Starts the claimed run on the machine; its terminal id, or why it did not start.
fn start(side: &dyn MachineSide, due: &Due, sha256: &str) -> Result<String, String> {
    let space = side.space(&due.root)?;
    let read = side.read(&due.root, &due.path)?;
    if read.script.sha256 != sha256 {
        return Err("the script on the machine is not the content that was trusted".into());
    }
    let runner = read
        .runner
        .as_deref()
        .ok_or_else(|| format!("agent-scripts was not found on {}", due.machine))?;
    let argv = triggered_argv(runner, &due.root, &due.path, sha256);
    let argv = crate::scripts::remote::sandboxed(&read, argv)?;
    side.start(&space, &due.root, &read.script.name, &argv)
}

/// The text of the script of a read, as the file has it.
fn file_text(read: &ScriptReadResult) -> String {
    if read.frontmatter.is_empty() {
        read.prompt.clone()
    } else {
        format!("---\n{}---\n{}", read.frontmatter, read.prompt)
    }
}

fn parsed(read: &ScriptReadResult) -> Option<format::Script> {
    format::parse(Path::new(&read.script.path), &file_text(read)).ok()
}

/// The triggers of a read that can be registered (`schedule`, `timezone`); an unreadable one is
/// left out, and so is a GitHub trigger (bots are local, #1842); the server checks the rest.
pub fn triggers_of(read: &ScriptReadResult) -> Vec<ScheduleTrigger> {
    let Some(script) = parsed(read) else {
        return Vec::new();
    };
    schedule_ask(&script, Err(String::new()), 0, None)
        .map(|ask| ask.triggers)
        .unwrap_or_default()
        .into_iter()
        .filter(|t| t.error.is_none() && t.github.is_none())
        .map(|t| ScheduleTrigger {
            schedule: t.cron,
            timezone: t.timezone,
        })
        .collect()
}

/// What the trust dialog says about the schedule of a machine's script: its triggers, and the
/// tools a triggered run keeps by the runner's built-in harness definitions (the machine's runner
/// config may narrow them further). `None` without `triggers`.
pub fn schedule_ask_of(read: &ScriptReadResult) -> Option<ScheduleAsk> {
    let script = parsed(read)?;
    let found = harness::find(&script.harness, &[], None);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    schedule_ask(&script, found, now, Some(github_triggers::LOCAL_ONLY))
}

/// The content of `read` is trusted with the schedule consent under `<machine>::<root>`.
pub fn consented(store: &TrustedScripts, machine: &str, read: &ScriptReadResult) -> bool {
    store
        .get(&machine_root(machine, &read.root))
        .and_then(|files| files.get(&read.script.path))
        .is_some_and(|t| t.schedule && t.sha256 == read.script.sha256)
}

/// Registers the script of `read` on `machine` when its content is consented and it has triggers,
/// else removes its registration.
pub fn sync(
    local: &dyn LocalServer,
    store: &TrustedScripts,
    machine: &str,
    read: &ScriptReadResult,
) -> Result<(), String> {
    let triggers = triggers_of(read);
    let (root, path) = (read.root.clone(), read.script.path.clone());
    let result = if consented(store, machine, read) && !triggers.is_empty() {
        local.register(&ScheduleRegister {
            root,
            path,
            sha256: read.script.sha256.clone(),
            machine: Some(machine.to_owned()),
            triggers,
        })
    } else {
        local
            .unregister(&ScheduleUnregister {
                root,
                path,
                machine: Some(machine.to_owned()),
            })
            .map(|_| ())
    };
    result.map_err(|e| e.to_string())
}

/// Brings the registrations of `machine` in line with the consents: every consented script of the
/// machine (and every registered one) is read there and [`sync`]ed. A script that cannot be read
/// (its space is closed, the file is gone) keeps its registration: at a due time the run then
/// fails with the reason, and the runner never runs a content it was not given the hash of.
pub fn reconcile(
    local: &dyn LocalServer,
    store: &TrustedScripts,
    machine: &str,
    side: &dyn MachineSide,
) -> Result<(), String> {
    let prefix = machine_root(machine, "");
    let mut scripts: BTreeSet<(String, String)> = store
        .iter()
        .filter_map(|(key, files)| Some((key.strip_prefix(&prefix)?, files)))
        .flat_map(|(root, files)| {
            (files.iter())
                .filter(|(_, t)| t.schedule)
                .map(|(path, _)| (root.to_owned(), path.clone()))
        })
        .collect();
    let mut errors = Vec::new();
    match local.registered(machine) {
        Ok(registered) => scripts.extend(registered),
        Err(e) => errors.push(format!("schedule.list: {e}")),
    }
    for (root, path) in scripts {
        let result = side
            .read(&root, &path)
            .and_then(|read| sync(local, store, machine, &read));
        if let Err(e) = result {
            errors.push(format!("{root}/{path}: {e}"));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

impl LocalServer for poimen_client::Client {
    fn claim(&self, claim: &ScheduleClaim) -> Result<ScheduleClaimed, ClientError> {
        let result = self.request("schedule.claim", json!(claim))?;
        serde_json::from_value(result).map_err(|e| ClientError::Protocol(e.to_string()))
    }

    fn started(&self, started: &ScheduleStarted) -> Result<(), ClientError> {
        self.request("schedule.started", json!(started)).map(|_| ())
    }

    fn ended(&self, ended: &ScheduleEnded) -> Result<(), ClientError> {
        self.request("schedule.ended", json!(ended)).map(|_| ())
    }

    fn registered(&self, machine: &str) -> Result<Vec<(String, String)>, ClientError> {
        let result = self.request("schedule.list", json!({}))?;
        let list: ScheduleList =
            serde_json::from_value(result).map_err(|e| ClientError::Protocol(e.to_string()))?;
        Ok(crate::scripts::schedule::registered_scripts(
            list,
            Some(machine),
        ))
    }

    fn register(&self, register: &ScheduleRegister) -> Result<(), ClientError> {
        self.request("schedule.register", json!(register))
            .map(|_| ())
    }

    fn unregister(&self, unregister: &ScheduleUnregister) -> Result<(), ClientError> {
        self.request("schedule.unregister", json!(unregister))
            .map(|_| ())
    }
}

/// The name of a new space for `root`: its last directory.
fn space_name(root: &str) -> String {
    let trimmed = root.trim_end_matches(['/', '\\']);
    let name = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed);
    if name.is_empty() {
        root.to_owned()
    } else {
        name.to_owned()
    }
}

impl MachineSide for poimen_client::Client {
    fn space(&self, root: &str) -> Result<String, String> {
        let wanted = root.trim_end_matches('/');
        let spaces = self.list_spaces().map_err(|e| e.to_string())?;
        if let Some(space) = spaces
            .iter()
            .find(|s| s.cwd.trim_end_matches('/') == wanted)
        {
            return Ok(space.id.clone());
        }
        self.create_space(&space_name(root), root)
            .map(|s| s.id)
            .map_err(|e| e.to_string())
    }

    fn read(&self, root: &str, path: &str) -> Result<ScriptReadResult, String> {
        self.scripts_read(root, path).map_err(|e| e.to_string())
    }

    fn start(&self, space: &str, cwd: &str, name: &str, argv: &[String]) -> Result<String, String> {
        self.create_terminal(&poimen_client::protocol::TerminalCreate {
            space_id: space.into(),
            cwd: Some(cwd.to_owned()),
            name: Some(name.to_owned()),
            command: Some(argv.to_vec()),
            placement: Some(poimen_client::protocol::Placement::Panel),
            ..Default::default()
        })
        .map(|t| t.id)
        .map_err(|e| e.to_string())
    }

    fn state(&self, terminal_id: &str) -> Result<RunState, String> {
        let terminals = self.list_terminals(None).map_err(|e| e.to_string())?;
        Ok(match terminals.iter().find(|t| t.id == terminal_id) {
            None => RunState::Gone,
            Some(t) if t.status == TerminalStatus::Exited => RunState::Exited(t.exit_code),
            Some(_) => RunState::Running,
        })
    }
}

/// The file of the followed runs: `~/.cache/poimen[-rc]/remote-schedule-runs.json`.
pub fn runs_file(home: &Path) -> PathBuf {
    home.join(".cache")
        .join(poimen_client::protocol::CHANNEL.named("poimen"))
        .join("remote-schedule-runs.json")
}

/// The `exit_code` of a `terminal.exited` event's data.
pub fn exit_of(data: &Value) -> Option<(String, Option<u32>)> {
    let id = data.get("terminal_id")?.as_str()?.to_owned();
    let code = data
        .get("exit_code")
        .and_then(Value::as_u64)
        .and_then(|c| u32::try_from(c).ok());
    Some((id, code))
}

/// The shared state of the app.
pub type Shared = Arc<RemoteSchedules>;

/// The state the app manages: the runs of `runs_file` (in memory without a home directory).
pub fn shared() -> Shared {
    Arc::new(
        crate::home_dir().map_or_else(RemoteSchedules::default, |h| {
            RemoteSchedules::with_file(runs_file(&h))
        }),
    )
}

/// Runs `f` with the client of the connected machine `name`, `None` when it is not connected.
fn with_machine<T>(
    handle: &AppHandle,
    name: &str,
    f: impl FnOnce(Option<&dyn MachineSide>) -> T,
) -> T {
    let machines = handle.state::<crate::SharedMachines>();
    let backend = machines.connected_backend(name).ok();
    let client = backend.as_ref().and_then(|b| b.agent_client());
    f(client.map(|c| c as &dyn MachineSide))
}

/// `schedule.due` of the local server's events: claimed and started off the event thread.
pub fn on_local_event(handle: &AppHandle, event: &BackendEvent) {
    if event.kind != "schedule.due" {
        return;
    }
    let Ok(due) = serde_json::from_value::<Due>(event.data.clone()) else {
        return;
    };
    let handle = handle.clone();
    std::thread::spawn(move || {
        let runs = handle.state::<Shared>();
        let local = poimen_client::Client::default();
        with_machine(&handle, &due.machine, |side| {
            runs.on_due(&local, side, &due)
        });
    });
}

/// An event of `machine`: the end of a run (`terminal.exited`), or changed scripts
/// (`scripts.changed`) whose registrations follow.
pub fn on_machine_event(handle: &AppHandle, machine: &str, event: &BackendEvent) {
    let exit = match event.kind.as_str() {
        "terminal.exited" => exit_of(&event.data),
        "scripts.changed" => None,
        _ => return,
    };
    let (handle, machine) = (handle.clone(), machine.to_owned());
    std::thread::spawn(move || {
        let local = poimen_client::Client::default();
        match exit {
            Some((terminal, code)) => {
                handle
                    .state::<Shared>()
                    .on_exit(&local, &machine, &terminal, code);
            }
            None => reconcile_machine(&handle, &local, &machine),
        }
    });
}

fn reconcile_machine(handle: &AppHandle, local: &poimen_client::Client, machine: &str) {
    let Some(home) = crate::home_dir() else {
        return;
    };
    let store = poimen_core::script_trust::trusted_scripts(&home);
    with_machine(handle, machine, |side| {
        if let Some(side) = side {
            // Tried again at the next connection or change.
            let _ = reconcile(local, &store, machine, side);
        }
    });
}

/// A machine became connected: the runs whose end was not seen are read again and the
/// registrations of its scripts follow the consents.
pub fn on_machine_state(handle: &AppHandle, status: &crate::machines::MachineStatus) {
    if !matches!(status.state, crate::machines::State::Connected { .. }) {
        return;
    }
    let (handle, machine) = (handle.clone(), status.config.name.clone());
    std::thread::spawn(move || {
        let local = poimen_client::Client::default();
        with_machine(&handle, &machine, |side| {
            if let Some(side) = side {
                handle.state::<Shared>().recover(&local, &machine, side);
            }
        });
        reconcile_machine(&handle, &local, &machine);
    });
}

#[cfg(test)]
#[path = "schedules_remote_tests.rs"]
mod tests;
