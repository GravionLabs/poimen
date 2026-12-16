//! Running an agent script by hand (#1094, ADR 0019 "poimen as a host"): a new terminal pane of the
//! space runs `agent-scripts run <path> --expect-sha256 <hash> --dir <dir> …`. The file is read
//! once; the hash of that read is what trust stores and what the runner is told to expect, so a
//! file changed after the check is refused by the runner, not run. The arguments go to the pane as
//! argv, never through a shell.

use super::edit::{Place, Places, target};
use super::schedule::{ScheduleAsk, schedule_of};
use super::text;
use agent_scripts::dir;
use poimen_core::github::SystemRunner;
use poimen_core::script_trust::{ScriptTrust, TrustedScripts, script_trust, trust_script};
use poimen_core::trust::sha256_hex;
use poimen_protocol::ScriptEvent;
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};
use tauri::State;

#[path = "scripts_event.rs"]
pub mod event;

/// What the user gave a run.
#[derive(Debug, Clone, Default)]
pub struct Request {
    pub place: Option<Place>,
    pub file: String,
    pub inputs: BTreeMap<String, String>,
    /// The value of `{file}`.
    pub active_file: Option<String>,
    /// The value of `{selection}`.
    pub selection: Option<String>,
    /// The hash the user trusted in the dialog.
    pub trusted_hash: Option<String>,
    /// The user gave the schedule consent with that trust (#1357); counts for a script with
    /// `triggers` only.
    pub schedule: bool,
    /// The issue or pull request the workflow runs on (ADR 0038). With one, the runner of
    /// [`prepare`] is `poimen-server`, whose `script-run` takes the event.
    pub event: Option<ScriptEvent>,
}

/// What the trust dialog shows: the content of the read whose hash a trust would store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
    pub name: String,
    pub path: String,
    /// The frontmatter and the prompt, as read.
    pub text: String,
    pub hash: String,
    /// The script was trusted before, and its file changed.
    pub changed: bool,
    /// This content is trusted for manual runs; only the schedule consent is asked (#1357).
    pub trusted: bool,
    /// The schedule of a script with `triggers`, for the schedule consent (#1357).
    pub schedule: Option<ScheduleAsk>,
}

/// What `prepare` decided.
#[derive(Debug, PartialEq, Eq)]
pub enum Prepared {
    Ready { name: String, argv: Vec<String> },
    Ask(Ask),
}

/// The answer of `scripts_run`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum Outcome {
    #[serde(rename_all = "camelCase")]
    Started {
        terminal_id: String,
        name: String,
        /// The trust was stored, but the schedule could not be registered or removed.
        #[serde(skip_serializing_if = "Option::is_none")]
        schedule_error: Option<String>,
    },
    Ask(Ask),
}

/// The arguments of `poimen-server script-run`, for a workflow with the event in `event_file`.
fn event_argv(
    server: &Path,
    path: &str,
    hash: &str,
    dir: &str,
    inputs: &BTreeMap<String, String>,
    event_file: &Path,
) -> Vec<String> {
    let mut argv = vec![
        text(server),
        "script-run".to_owned(),
        path.to_owned(),
        format!("--expect-sha256={hash}"),
        format!("--dir={dir}"),
    ];
    argv.extend(inputs.iter().map(|(k, v)| format!("--input={k}={v}")));
    argv.push(format!("--event-file={}", text(event_file)));
    argv
}

/// The arguments of `agent-scripts run` for the script at `path` whose content has `hash`.
pub fn run_argv(
    runner: &Path,
    path: &str,
    hash: &str,
    dir: &str,
    inputs: &BTreeMap<String, String>,
    active_file: Option<&str>,
    selection_file: Option<&Path>,
) -> Vec<String> {
    let mut argv = vec![
        text(runner),
        "run".to_owned(),
        path.to_owned(),
        format!("--expect-sha256={hash}"),
        format!("--dir={dir}"),
    ];
    // The joined form keeps a value that starts with `-` a value.
    argv.extend(inputs.iter().map(|(k, v)| format!("--input={k}={v}")));
    argv.extend(active_file.map(|f| format!("--file={f}")));
    argv.extend(selection_file.map(|f| format!("--selection-file={}", text(f))));
    argv
}

static SELECTIONS: AtomicU64 = AtomicU64::new(0);
const SELECTION_KEEP: Duration = Duration::from_secs(24 * 60 * 60);

/// Makes sure `dir` exists and is a private directory (no symlink, mode 0700). A directory
/// somebody else made, or one open to others, is refused: another user could swap the file
/// between its write and the runner's read. Nothing is repaired in a directory we did not create.
fn private_dir(dir: &Path) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", dir.display());
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent).map_err(|e| fail(&e))?;
    }
    match std::fs::create_dir(dir) {
        Ok(()) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
                    .map_err(|e| fail(&e))?;
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(fail(&e)),
    }
    let meta = std::fs::symlink_metadata(dir).map_err(|e| fail(&e))?;
    if !meta.is_dir() {
        return Err(fail(&"not a directory"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err(fail(&"not private (needs mode 0700)"));
        }
    }
    Ok(())
}

/// The per-user directory of the selection files: the runtime dir of the session, else the cache
/// under the home directory. Never the shared temp dir.
fn selections_dir(home: Option<&Path>) -> Result<PathBuf, String> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| home.map(|h| h.join(".cache")))
        .ok_or("no per-user directory for the selection")?;
    Ok(base.join("poimen-script-selections"))
}

/// Writes `selection` to a new private file in `dir` and drops the files of older runs there.
fn write_selection(dir: &Path, selection: &str) -> Result<PathBuf, String> {
    private_dir(dir)?;
    for old in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let aged = old
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age > SELECTION_KEEP);
        if aged {
            let _ = std::fs::remove_file(old.path());
        }
    }
    let n = SELECTIONS.fetch_add(1, Ordering::Relaxed);
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let path = dir.join(format!("selection-{}-{stamp}-{n}.txt", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(&path)
        .and_then(|mut f| f.write_all(selection.as_bytes()))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// Reads the script once, checks what the run needs and trust, and builds the arguments.
/// `home` stores a fresh trust; `selections` is where a selection file goes.
#[allow(clippy::too_many_arguments)]
pub fn prepare(
    places: &Places,
    home: Option<&Path>,
    trusted: &TrustedScripts,
    runner: &Path,
    dir: &str,
    request: &Request,
    selections: &Path,
) -> Result<Prepared, String> {
    let place = request.place.ok_or("the place of the script is missing")?;
    let found = target(places, place, &request.file)?;
    let bytes = std::fs::read(&found.path).map_err(|e| format!("{}: {e}", found.path.display()))?;
    let hash = sha256_hex(&bytes);
    let script = match dir::load_bytes(&found.path, bytes.clone()).map_err(|e| e.to_string())? {
        Ok(script) => script,
        Err(invalid) => {
            let reasons: Vec<String> = invalid.errors.iter().map(ToString::to_string).collect();
            return Err(format!(
                "{} is not a valid script: {}",
                request.file,
                reasons.join("; ")
            ));
        }
    };
    let used = agent_scripts::expand::placeholders(&script.prompt);
    match &request.event {
        // Before trust and the run: a pull request field on an issue never starts.
        Some(event) => {
            if let Some(reason) = event::refusal(&script.prompt, event.kind) {
                return Err(format!("{}: {reason}", script.name));
            }
        }
        None if event::needed(&script.prompt) => {
            return Err(format!(
                "{} {}",
                script.name,
                poimen_core::gh_aw::NEEDS_EVENT
            ));
        }
        None => {}
    }
    for (name, input) in &script.inputs {
        let given = request.inputs.get(name).is_some_and(|v| !v.is_empty());
        if input.required && !given && input.default.is_none() {
            return Err(format!("the input {name} is required"));
        }
    }
    if used.contains(&"file") && request.active_file.is_none() {
        return Err("needs an open file".into());
    }
    let wants_selection = used.contains(&"selection");
    if wants_selection && request.selection.as_deref().is_none_or(str::is_empty) {
        return Err("needs a selection".into());
    }
    if let Some((root, relative)) = &found.trust {
        let state = script_trust(trusted, root, relative, &bytes);
        if state != ScriptTrust::Trusted {
            if request.trusted_hash.as_deref() != Some(hash.as_str()) {
                return Ok(Prepared::Ask(Ask {
                    name: script.name.clone(),
                    path: text(&found.path),
                    text: String::from_utf8_lossy(&bytes).into_owned(),
                    hash,
                    changed: state == ScriptTrust::Changed,
                    trusted: false,
                    schedule: schedule_of(&script),
                }));
            }
            let home = home.ok_or("the home directory is not known")?;
            // The bytes of the read above: what the user saw is what is stored.
            let consent = request.schedule && !script.triggers.is_empty();
            trust_script(home, root, relative, &bytes, consent)?;
        }
    }
    let selection_file = match (&request.selection, wants_selection) {
        (Some(selection), true) => Some(write_selection(selections, selection)?),
        _ => None,
    };
    // Only what the script declares: the runner ignores the rest, and so do we.
    let inputs: BTreeMap<String, String> = request
        .inputs
        .iter()
        .filter(|(k, v)| script.inputs.contains_key(*k) && !v.is_empty())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let argv = match &request.event {
        Some(event) => {
            let json = serde_json::to_string(event).map_err(|e| e.to_string())?;
            let file = write_selection(selections, &json)?;
            event_argv(runner, &text(&found.path), &hash, dir, &inputs, &file)
        }
        None => run_argv(
            runner,
            &text(&found.path),
            &hash,
            dir,
            &inputs,
            request
                .active_file
                .as_deref()
                .filter(|_| used.contains(&"file")),
            selection_file.as_deref(),
        ),
    };
    Ok(Prepared::Ready {
        name: script.name,
        argv,
    })
}

/// Runs the script `file` of `place` in a new pane of the space `space_id` whose directory is
/// `dir`. A project script that is not trusted answers `ask` with what was read; asking again with
/// `trusted_hash` set to its hash stores the trust and runs it. Only a space on this machine.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn scripts_run(
    backend: State<'_, crate::Shared>,
    space_id: String,
    dir: String,
    place: Place,
    file: String,
    inputs: Option<BTreeMap<String, String>>,
    active_file: Option<String>,
    selection: Option<String>,
    trusted_hash: Option<String>,
    schedule: Option<bool>,
    event: Option<event::Item>,
) -> Result<Outcome, String> {
    crate::on_backend(backend.inner(), move |b| {
        if event.is_some() && place != Place::Workflows {
            return Err("only a gh-aw workflow runs on an issue or pull request".into());
        }
        let (runner, event) = match event {
            Some(item) => {
                let server = event::server()?;
                (server, Some(event::fetch(&SystemRunner, &item)?))
            }
            None => {
                let runner = crate::agent_scripts_bin::locate().map_err(|e| e.to_string())?;
                (runner, None)
            }
        };
        let home = crate::home_dir();
        let trusted = home
            .as_deref()
            .map(poimen_core::script_trust::trusted_scripts)
            .unwrap_or_default();
        let places = Places::new(Some(Path::new(&dir)), dir::user_scripts_dir());
        let answered = trusted_hash.is_some();
        let request = Request {
            place: Some(place),
            file,
            inputs: inputs.unwrap_or_default(),
            active_file,
            selection,
            trusted_hash,
            schedule: schedule.unwrap_or(false),
            event,
        };
        let selections = selections_dir(home.as_deref())?;
        match prepare(
            &places,
            home.as_deref(),
            &trusted,
            &runner,
            &dir,
            &request,
            &selections,
        )? {
            Prepared::Ask(ask) => Ok(Outcome::Ask(ask)),
            Prepared::Ready { name, argv } => {
                // A trust just answered registers (or removes) the schedule of this file.
                let schedule_error = match (answered, home.as_deref()) {
                    (true, Some(home)) => target(&places, place, &request.file)
                        .ok()
                        .and_then(|t| t.trust)
                        .and_then(|(root, path)| {
                            super::schedule::sync_local(home, &root, &path).err()
                        }),
                    _ => None,
                };
                let terminal = b
                    .create_program_terminal(&space_id, &dir, &name, &argv)?
                    .ok_or("the backend did not report the new pane")?;
                Ok(Outcome::Started {
                    terminal_id: terminal,
                    name,
                    schedule_error,
                })
            }
        }
    })
    .await
}

#[cfg(test)]
#[path = "scripts_run_tests.rs"]
mod tests;
