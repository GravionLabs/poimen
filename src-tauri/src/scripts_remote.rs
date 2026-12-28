//! The agent scripts of a space on a machine (#1097, ADR 0019 "poimen as a host", ADR 0020
//! "Remote machines"): the machine's `poimen-server` lists and reads them (`scripts.list`,
//! `scripts.read`); the app keeps the trust of each under `<machine>::<root>` in `trustedScripts`
//! and runs `agent-scripts run …` as a new terminal on that machine. The file is read once on the
//! machine: the hash of that read is what trust stores and what the runner is told to expect.
//! Remote scripts are read-only, there are no user scripts of a machine, and a `{selection}`
//! cannot be passed yet. The schedule consent of a machine's script (#1599) is stored under the
//! same key and registers its schedule with the local server (`crate::schedules::remote`).

use super::edit::Place;
use super::run::{Ask, Outcome, run_argv};
use super::schedule::TrustOutcome;
use super::{ScriptInput, ScriptList, ScriptRow};
use crate::SharedMachines;
use crate::backend::{ServerBackend, TerminalBackend};
use agent_scripts::dir::{GH_AW_WORKFLOWS, PROJECT_SCRIPTS};
use poimen_client::ClientError;
use poimen_client::protocol::{ErrorCode, ScriptInfo, ScriptListing, ScriptReadResult};
use poimen_core::gh_aw;
use poimen_core::github_triggers;
use poimen_core::script_trust::{
    ScriptTrust, TrustedScripts, machine_root, script_trust_hash, trust_script_hash,
    trusted_scripts,
};
use std::collections::BTreeMap;
use std::path::Path;
use tauri::State;

/// Why a script that uses `{selection}` does not run on a machine.
pub const SELECTION_REFUSED: &str = "a selection cannot be passed to a remote run yet";

/// The error of a server that predates `scripts.list` (it answers `unknown_method`).
pub fn too_old(machine: &str) -> String {
    format!("the poimen-server on {machine} is too old for agent scripts: update it")
}

/// The text of a failed request to the server of `machine`.
fn error_text(machine: &str, e: ClientError) -> String {
    match e {
        ClientError::Server {
            code: ErrorCode::UnknownMethod,
            ..
        } => too_old(machine),
        other => other.to_string(),
    }
}

/// A path of the machine: `root` and a `/` separated path below it.
fn on_machine(root: &str, relative: &str) -> String {
    format!("{}/{relative}", root.trim_end_matches('/'))
}

fn row(info: ScriptInfo, root: &str, trust: ScriptTrust, consented: bool) -> ScriptRow {
    let is_github = |t: &String| t.starts_with(github_triggers::LIST_PREFIX);
    let github_reason =
        (info.triggers.iter().any(is_github)).then(|| github_triggers::LOCAL_ONLY.to_owned());
    // A trusted script with `triggers` whose content has no schedule consent (#1357, #1599); its
    // GitHub triggers are never registered, so they ask for none (#1842).
    let scheduled = !info.triggers.iter().all(is_github);
    let needs_schedule_consent = trust == ScriptTrust::Trusted && scheduled && !consented;
    ScriptRow {
        path: on_machine(root, &info.path),
        file_name: info.file_name,
        name: info.name,
        description: info.description,
        harness: info.harness,
        triggers: info.triggers,
        errors: info.errors,
        hidden: None,
        trust: Some(trust),
        needs_schedule_consent,
        github_reason,
        dropped_tools: Vec::new(),
        inputs: info
            .inputs
            .into_iter()
            .map(|i| ScriptInput {
                name: i.name,
                description: i.description,
                default: i.default,
                required: i.required,
            })
            .collect(),
        uses_file: info.uses_file,
        uses_selection: info.uses_selection,
        gh_aw: info.gh_aw,
        // "Run on GitHub" is for spaces on this machine only (#1892).
        compiled: false,
        notices: info.notices,
        needs_event: info.needs_event,
        sandbox: None,
        declared_sandbox: None,
        // A workflow runs on an issue or pull request in a space of this machine only.
        issue_refusal: None,
        pull_refusal: None,
    }
}

/// The path below the root of the file `file` of `place` (a user script has none on a machine).
fn relative_path(place: Place, file: &str) -> Result<String, String> {
    match place {
        Place::Project => Ok(format!("{PROJECT_SCRIPTS}/{file}")),
        Place::Workflows => Ok(format!("{GH_AW_WORKFLOWS}/{file}")),
        Place::User => Err("a machine has no user scripts".into()),
    }
}

/// The list of the Scripts tab for the listing of `machine`: its project scripts with their trust
/// under `<machine>::<root>`; no user scripts.
pub fn list_rows(machine: &str, listing: ScriptListing, trusted: &TrustedScripts) -> ScriptList {
    let key = machine_root(machine, &listing.root);
    let project = listing
        .scripts
        .into_iter()
        .map(|info| {
            let trust = script_trust_hash(trusted, &key, &info.path, &info.sha256);
            let consented = (trusted.get(&key).and_then(|f| f.get(&info.path)))
                .is_some_and(|t| t.schedule && t.sha256 == info.sha256);
            row(info, &listing.root, trust, consented)
        })
        .collect();
    ScriptList {
        project_dir: Some(on_machine(&listing.root, PROJECT_SCRIPTS)),
        project_dir_exists: listing.dir_exists,
        user_dir: None,
        project,
        user: Vec::new(),
        errors: listing.errors,
    }
}

/// What the user gave a remote run.
#[derive(Debug, Clone, Default)]
pub struct Request {
    pub inputs: BTreeMap<String, String>,
    /// The value of `{file}`.
    pub active_file: Option<String>,
    /// The hash the user trusted in the dialog.
    pub trusted_hash: Option<String>,
    /// The dialog's answer included the schedule consent (#1599).
    pub schedule: bool,
}

/// What [`prepare`] decided.
#[derive(Debug, PartialEq, Eq)]
pub enum Prepared {
    /// Run `argv`; with `trust` the hash of the read is stored first.
    Ready {
        name: String,
        argv: Vec<String>,
        trust: bool,
    },
    Ask(Ask),
}

/// Checks the script `read` of `machine` (what the run needs, trust under `<machine>::<root>`) and
/// builds the arguments of `agent-scripts run` for the space directory `dir` on the machine.
/// Nothing is created: every refusal is an error before the run.
pub fn prepare(
    machine: &str,
    read: &ScriptReadResult,
    dir: &str,
    trusted: &TrustedScripts,
    request: &Request,
) -> Result<Prepared, String> {
    let script = &read.script;
    if !script.errors.is_empty() {
        return Err(format!(
            "{} is not a valid script: {}",
            script.file_name,
            script.errors.join("; ")
        ));
    }
    if script.uses_selection {
        return Err(SELECTION_REFUSED.into());
    }
    if script.needs_event {
        return Err(format!("{} {}", script.name, gh_aw::NEEDS_EVENT));
    }
    let runner = read
        .runner
        .as_deref()
        .ok_or_else(|| format!("agent-scripts was not found on {machine}"))?;
    for input in &script.inputs {
        let given = request
            .inputs
            .get(&input.name)
            .is_some_and(|v| !v.is_empty());
        if input.required && !given && input.default.is_none() {
            return Err(format!("the input {} is required", input.name));
        }
    }
    if script.uses_file && request.active_file.is_none() {
        return Err("needs an open file".into());
    }
    let key = machine_root(machine, &read.root);
    let path = on_machine(&read.root, &script.path);
    let hash = &script.sha256;
    let state = script_trust_hash(trusted, &key, &script.path, hash);
    let trust = state != ScriptTrust::Trusted;
    if trust && request.trusted_hash.as_deref() != Some(hash.as_str()) {
        return Ok(Prepared::Ask(ask_of(read, state)));
    }
    // Only what the script declares, as for a local run.
    let inputs: BTreeMap<String, String> = request
        .inputs
        .iter()
        .filter(|(k, v)| script.inputs.iter().any(|i| &i.name == *k) && !v.is_empty())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let argv = run_argv(
        Path::new(runner),
        &path,
        hash,
        dir,
        &inputs,
        request.active_file.as_deref().filter(|_| script.uses_file),
        None,
    );
    Ok(Prepared::Ready {
        name: script.name.clone(),
        argv,
        trust,
    })
}

/// `argv` under the sandbox profile of the machine's project script, with this computer's
/// default (ADR 0044).
pub(crate) fn sandboxed(read: &ScriptReadResult, argv: Vec<String>) -> Result<Vec<String>, String> {
    let file = Path::new(&read.root).join(&read.script.path);
    let text = ask_text(read).into_bytes();
    match agent_scripts::dir::load_bytes(&file, text) {
        Ok(Ok(script)) => super::run::sandboxed(crate::home_dir().as_deref(), &script, true, argv),
        _ => Err(format!("{}: the script cannot be read", read.script.name)),
    }
}

/// The file of the read, as it was.
fn ask_text(read: &ScriptReadResult) -> String {
    if read.frontmatter.is_empty() {
        read.prompt.clone()
    } else {
        format!("---\n{}---\n{}", read.frontmatter, read.prompt)
    }
}

/// What the trust dialog shows of the read `read` whose trust is `state`, with its schedule.
pub fn ask_of(read: &ScriptReadResult, state: ScriptTrust) -> Ask {
    let script = &read.script;
    let text = ask_text(read);
    Ask {
        name: script.name.clone(),
        path: on_machine(&read.root, &script.path),
        text,
        hash: script.sha256.clone(),
        changed: state == ScriptTrust::Changed,
        trusted: state == ScriptTrust::Trusted,
        schedule: crate::schedules::remote::schedule_ask_of(read),
    }
}

/// Stores the trust of the read `read` of `machine` (with the schedule consent when `schedule`
/// is set and the script has `triggers`) and registers or removes its schedule with the local
/// server; the error of that registration.
fn store_trust(
    machine: &str,
    read: &ScriptReadResult,
    schedule: bool,
) -> Result<Option<String>, String> {
    let home = crate::home_dir().ok_or("the home directory is not known")?;
    let key = machine_root(machine, &read.root);
    let consent = schedule && !read.script.triggers.is_empty();
    trust_script_hash(&home, &key, &read.script.path, &read.script.sha256, consent)?;
    let store = trusted_scripts(&home);
    let local = poimen_client::Client::default();
    Ok(crate::schedules::remote::sync(&local, &store, machine, read).err())
}

fn trusted_store() -> TrustedScripts {
    crate::home_dir()
        .as_deref()
        .map(trusted_scripts)
        .unwrap_or_default()
}

/// The project scripts of the space directory `dir` on `machine`, read by its server. Read only.
#[tauri::command]
pub async fn scripts_remote_list(
    machines: State<'_, SharedMachines>,
    machine: String,
    dir: String,
) -> Result<ScriptList, String> {
    let backend = machines.connected_backend(&machine)?;
    tauri::async_runtime::spawn_blocking(move || {
        let client = backend.agent_client().ok_or("no client for the machine")?;
        let listing = client
            .scripts_list(&dir)
            .map_err(|e| error_text(&machine, e))?;
        Ok(list_rows(&machine, listing, &trusted_store()))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Runs the project script `file` (a file name in `.agents/scripts/`, or in `.github/workflows/`
/// with the place `workflows`) of the space `space_id`
/// (qualified `<machine>::<id>`) whose directory on the machine is `dir`, as a new terminal there.
/// An untrusted or changed script answers `ask` with what was read; asking again with
/// `trusted_hash` set to its hash stores the trust and runs it.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn scripts_remote_run(
    machines: State<'_, SharedMachines>,
    space_id: String,
    dir: String,
    file: String,
    place: Option<Place>,
    inputs: Option<BTreeMap<String, String>>,
    active_file: Option<String>,
    trusted_hash: Option<String>,
    schedule: Option<bool>,
) -> Result<Outcome, String> {
    let path = relative_path(place.unwrap_or(Place::Project), &file)?;
    let (Some(machine), own_space) = crate::machines::split_id(&space_id) else {
        return Err(format!("{space_id} is not a space of a machine"));
    };
    let (machine, own_space) = (machine.to_owned(), own_space.to_owned());
    let backend = machines.connected_backend(&machine)?;
    tauri::async_runtime::spawn_blocking(move || {
        let client = backend.agent_client().ok_or("no client for the machine")?;
        let read = client
            .scripts_read(&dir, &path)
            .map_err(|e| error_text(&machine, e))?;
        let request = Request {
            inputs: inputs.unwrap_or_default(),
            active_file,
            trusted_hash,
            schedule: schedule.unwrap_or(false),
        };
        match prepare(&machine, &read, &dir, &trusted_store(), &request)? {
            Prepared::Ask(ask) => Ok(Outcome::Ask(ask)),
            Prepared::Ready { name, argv, trust } => {
                let argv = sandboxed(&read, argv)?;
                let schedule_error = if trust {
                    store_trust(&machine, &read, request.schedule)?
                } else {
                    None
                };
                let terminal = backend
                    .create_program_terminal(&own_space, &dir, &name, &argv)?
                    .ok_or("the machine did not report the new pane")?;
                Ok(Outcome::Started {
                    terminal_id: format!("{machine}::{terminal}"),
                    name,
                    schedule_error,
                    // A remote run gets no safe-output tools (#1889).
                    run: None,
                })
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The trust dialog of the project script `file` of the space `space_id` of a machine, without a
/// run: "Review schedule" of the Scripts tab (#1599).
#[tauri::command]
pub async fn scripts_remote_trust_ask(
    machines: State<'_, SharedMachines>,
    space_id: String,
    dir: String,
    file: String,
) -> Result<Ask, String> {
    let (machine, backend) = machine_of(&machines, &space_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let client = backend.agent_client().ok_or("no client for the machine")?;
        let path = format!("{PROJECT_SCRIPTS}/{file}");
        let read = client
            .scripts_read(&dir, &path)
            .map_err(|e| error_text(&machine, e))?;
        let key = machine_root(&machine, &read.root);
        let state = script_trust_hash(
            &trusted_store(),
            &key,
            &read.script.path,
            &read.script.sha256,
        );
        Ok(ask_of(&read, state))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Answers the trust dialog of [`scripts_remote_trust_ask`]: stores the trust (with the schedule
/// consent when `schedule` is set) when the file on the machine still has the hash `hash`, then
/// registers or removes its schedule; another content asks again and stores nothing.
#[tauri::command]
pub async fn scripts_remote_trust(
    machines: State<'_, SharedMachines>,
    space_id: String,
    dir: String,
    file: String,
    hash: String,
    schedule: bool,
) -> Result<TrustOutcome, String> {
    let (machine, backend) = machine_of(&machines, &space_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let client = backend.agent_client().ok_or("no client for the machine")?;
        let path = format!("{PROJECT_SCRIPTS}/{file}");
        let read = client
            .scripts_read(&dir, &path)
            .map_err(|e| error_text(&machine, e))?;
        if read.script.sha256 != hash {
            let key = machine_root(&machine, &read.root);
            let state = script_trust_hash(
                &trusted_store(),
                &key,
                &read.script.path,
                &read.script.sha256,
            );
            return Ok(TrustOutcome::Ask(ask_of(&read, state)));
        }
        Ok(TrustOutcome::Trusted {
            schedule_error: store_trust(&machine, &read, schedule)?,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The machine of the qualified space id and its connected backend.
fn machine_of(
    machines: &SharedMachines,
    space_id: &str,
) -> Result<(String, std::sync::Arc<crate::poimen_backend::PoimenBackend>), String> {
    let (Some(machine), _) = crate::machines::split_id(space_id) else {
        return Err(format!("{space_id} is not a space of a machine"));
    };
    let backend = machines.connected_backend(machine)?;
    Ok((machine.to_owned(), backend))
}

#[cfg(test)]
#[path = "scripts_remote_tests.rs"]
mod tests;
