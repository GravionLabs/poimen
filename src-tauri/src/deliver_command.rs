//! The command that watches the deliver runs; the watch itself is in `deliver.rs`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use poimen_client::ClientError;
use poimen_client::protocol::{RunCommand, RunCommandKind, RunCommandResult};
use poimen_core::agent_events::RepoRef;
use poimen_core::run_commands;
use tauri::{AppHandle, Emitter, State};

use crate::backend::Backend;
use crate::space_status::UNKNOWN_METHOD;
use crate::{DeliverWatch, Shared, SharedMachines, deliver};

/// How old the terminal list may be before a run it does not name asks the backend again.
const TERMINALS_TTL: Duration = Duration::from_secs(2);

/// The directory of the terminal of a run, from the backend's snapshot.
fn terminal_dir(backend: Shared) -> deliver::TerminalDir {
    let cache: Mutex<(Option<Instant>, HashMap<String, String>)> = Mutex::default();
    Arc::new(move |run| {
        let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
        let stale = cache.0.is_none_or(|at| at.elapsed() >= TERMINALS_TTL);
        if stale && !cache.1.contains_key(run) {
            if let Ok(snapshot) = backend.snapshot() {
                cache.1 = snapshot
                    .terminals
                    .into_iter()
                    .filter_map(|t| Some((t.run?, t.cwd?)))
                    .collect();
            }
            cache.0 = Some(Instant::now());
        }
        cache.1.get(run).cloned()
    })
}

/// Watches the deliver runs (progress events in the shared event directory and in
/// `<git-common-dir>/.agents/events`, else the status file `.agents/deliver-loop/status.json`) of the repositories of `dirs` (one watch per
/// repository: its worktrees count as one, named by the toplevel of the first), replacing the
/// watched set; each change arrives as a `deliver` event `{ root, read }`, first with the current
/// content. Returns the watched roots. Read-only.
#[tauri::command]
pub async fn deliver_watch(
    app: AppHandle,
    watch: State<'_, DeliverWatch>,
    backend: State<'_, Shared>,
    dirs: Vec<String>,
) -> Result<Vec<String>, String> {
    let (roots, repos) = tauri::async_runtime::spawn_blocking(move || {
        let roots = crate::git::repo_roots(&dirs);
        let repos: Vec<RepoRef> = roots.iter().filter_map(|r| RepoRef::of(r)).collect();
        (roots, repos)
    })
    .await
    .map_err(|e| e.to_string())?;
    let mut watches = watch.0.lock().map_err(|e| e.to_string())?;
    *watches.context.repos.lock().map_err(|e| e.to_string())? = repos;
    if watches.context.terminal_dir.is_none() {
        watches.context.terminal_dir = Some(terminal_dir(backend.inner().clone()));
    }
    let current = watches.handles.keys().cloned().collect();
    let (stop, start) = deliver::plan(&current, &roots);
    for root in stop {
        watches.handles.remove(&root);
    }
    for root in start {
        let (app, name) = (app.clone(), root.clone());
        let context = watches.context.clone();
        let handle = deliver::watch(PathBuf::from(&root), context, move |read| {
            let _ = app.emit("deliver", serde_json::json!({ "root": name, "read": read }));
        });
        watches.handles.insert(root, handle);
    }
    Ok(roots)
}

/// The command id of a `run.command` answer (#1600). The error is the server's own message, or
/// [`UNKNOWN_METHOD`] alone for a server that predates the request: the frontend tells that one
/// apart and disables the controls.
fn remote_answer(answer: Result<RunCommandResult, ClientError>) -> Result<String, String> {
    match answer {
        Ok(result) => Ok(result.id),
        Err(e) if e.is_unknown_method() => Err(UNKNOWN_METHOD.to_owned()),
        Err(ClientError::Server { message, .. }) => Err(message),
        Err(e) => Err(e.to_string()),
    }
}

/// Sends a run command (`run.stop`, `attention.answer`; agent-events ADR 0005, `jsonl-file`
/// binding) to a run and returns the command id: for a run of the repository at `root` on this
/// machine it writes the file next to the run file; for a run on `machine` it asks that machine's
/// server, which must be connected now (never queued, never written here). The command takes
/// effect only when the run's events say so (`command.accepted`); poimen writes no event file.
#[tauri::command]
pub async fn deliver_run_command(
    machines: State<'_, SharedMachines>,
    root: String,
    run: String,
    machine: Option<String>,
    request: RunCommandKind,
    ts: String,
) -> Result<String, String> {
    let remote = machine
        .map(|name| machines.connected_backend(&name))
        .transpose()?;
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(backend) = remote {
            let client = backend
                .agent_client()
                .ok_or("this machine takes no run commands")?;
            let params = RunCommand {
                run,
                command: request,
            };
            return remote_answer(client.run_command(&params));
        }
        let sources =
            deliver::Sources::of(std::path::Path::new(&root), deliver::Context::default());
        let dirs: Vec<PathBuf> = [sources.shared, sources.legacy]
            .into_iter()
            .flatten()
            .collect();
        run_commands::send(&dirs, &run, &request, &ts)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Adds `host`, which a sandbox refused (#2165), to the hosts of the user of this computer's
/// server, or of that of `machine`. The next request to it passes.
#[tauri::command]
pub async fn sandbox_allow_host(
    machines: State<'_, SharedMachines>,
    backend: State<'_, Shared>,
    host: String,
    machine: Option<String>,
) -> Result<(), String> {
    let server = match machine {
        Some(name) => machines.connected_backend(&name)? as Shared,
        None => backend.inner().clone(),
    };
    tauri::async_runtime::spawn_blocking(move || {
        let client = server
            .agent_client()
            .ok_or("this backend takes no sandbox hosts")?;
        client.sandbox_allow(&host).map_err(|e| {
            if e.is_unknown_method() {
                "The server is too old for this: update it.".to_owned()
            } else {
                e.to_string()
            }
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use poimen_client::protocol::ErrorCode;

    #[test]
    fn an_old_server_is_told_apart_from_a_refusal() {
        let refused = |code| {
            remote_answer(Err(ClientError::Server {
                code,
                message: "the run r1 does not accept run.stop".into(),
            }))
        };
        assert_eq!(
            refused(ErrorCode::UnknownMethod),
            Err(UNKNOWN_METHOD.to_owned())
        );
        assert_eq!(
            refused(ErrorCode::InvalidRequest),
            Err("the run r1 does not accept run.stop".to_owned())
        );
        let written = RunCommandResult { id: "c1".into() };
        assert_eq!(remote_answer(Ok(written)), Ok("c1".to_owned()));
    }
}
