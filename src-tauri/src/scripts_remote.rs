//! The agent scripts of a space on a machine (#1097, ADR 0019 "poimen as a host", ADR 0020
//! "Remote machines"): the machine's `poimen-server` lists and reads them (`scripts.list`,
//! `scripts.read`); the app keeps the trust of each under `<machine>::<root>` in `trustedScripts`
//! and runs `agent-scripts run …` as a new terminal on that machine. The file is read once on the
//! machine: the hash of that read is what trust stores and what the runner is told to expect.
//! Remote scripts are read-only, there are no user scripts of a machine, and a `{selection}`
//! cannot be passed yet.

use super::run::{Ask, Outcome, run_argv};
use super::{ScriptInput, ScriptList, ScriptRow};
use crate::SharedMachines;
use crate::backend::Backend;
use agent_scripts::dir::PROJECT_SCRIPTS;
use poimen_client::ClientError;
use poimen_client::protocol::{ErrorCode, ScriptInfo, ScriptListing, ScriptReadResult};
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

fn row(info: ScriptInfo, root: &str, trust: ScriptTrust) -> ScriptRow {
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
        needs_schedule_consent: false,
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
            row(info, &listing.root, trust)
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
        let text = if read.frontmatter.is_empty() {
            read.prompt.clone()
        } else {
            format!("---\n{}---\n{}", read.frontmatter, read.prompt)
        };
        return Ok(Prepared::Ask(Ask {
            name: script.name.clone(),
            path,
            text,
            hash: hash.clone(),
            changed: state == ScriptTrust::Changed,
            // The schedule consent is local only for now.
            trusted: false,
            schedule: None,
        }));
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

/// Runs the project script `file` (a file name in `.agents/scripts/`) of the space `space_id`
/// (qualified `<machine>::<id>`) whose directory on the machine is `dir`, as a new terminal there.
/// An untrusted or changed script answers `ask` with what was read; asking again with
/// `trusted_hash` set to its hash stores the trust and runs it.
#[tauri::command]
pub async fn scripts_remote_run(
    machines: State<'_, SharedMachines>,
    space_id: String,
    dir: String,
    file: String,
    inputs: Option<BTreeMap<String, String>>,
    active_file: Option<String>,
    trusted_hash: Option<String>,
) -> Result<Outcome, String> {
    let (Some(machine), own_space) = crate::machines::split_id(&space_id) else {
        return Err(format!("{space_id} is not a space of a machine"));
    };
    let (machine, own_space) = (machine.to_owned(), own_space.to_owned());
    let backend = machines.connected_backend(&machine)?;
    tauri::async_runtime::spawn_blocking(move || {
        let client = backend.agent_client().ok_or("no client for the machine")?;
        let path = format!("{PROJECT_SCRIPTS}/{file}");
        let read = client
            .scripts_read(&dir, &path)
            .map_err(|e| error_text(&machine, e))?;
        let request = Request {
            inputs: inputs.unwrap_or_default(),
            active_file,
            trusted_hash,
        };
        match prepare(&machine, &read, &dir, &trusted_store(), &request)? {
            Prepared::Ask(ask) => Ok(Outcome::Ask(ask)),
            Prepared::Ready { name, argv, trust } => {
                if trust {
                    let home = crate::home_dir().ok_or("the home directory is not known")?;
                    let key = machine_root(&machine, &read.root);
                    trust_script_hash(&home, &key, &read.script.path, &read.script.sha256, false)?;
                }
                let terminal = backend
                    .create_program_terminal(&own_space, &dir, &name, &argv)?
                    .ok_or("the machine did not report the new pane")?;
                Ok(Outcome::Started {
                    terminal_id: format!("{machine}::{terminal}"),
                    name,
                    schedule_error: None,
                })
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
#[path = "scripts_remote_tests.rs"]
mod tests;
