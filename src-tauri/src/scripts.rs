//! The agent scripts of a space (ADR 0019): the project's `.agents/scripts/*.md` and the user's
//! scripts, listed through the runner's library (`agent-scripts`, never a parser of poimen's own),
//! and a watch that says when a file of either directory changed. The writes are in
//! `scripts_edit.rs`; nothing here runs a script.

use agent_scripts::dir::{self, Entry, Source};
use agent_scripts::expand;
use notify::{EventKind, RecursiveMode, Watcher};
use poimen_core::script_trust::{
    ScriptTrust, TrustedScripts, schedule_consent, script_trust, trusted_scripts,
};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

/// One script file of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptRow {
    pub path: String,
    pub file_name: String,
    /// The script's name; of an invalid file the name the library counts it under.
    pub name: String,
    pub description: Option<String>,
    pub harness: Option<String>,
    /// One text per trigger (`schedule <cron> (<time zone>)`).
    pub triggers: Vec<String>,
    /// The library's reasons (`key: reason`); empty for a valid script.
    pub errors: Vec<String>,
    /// Why a user script does not count: a project script of the same name replaces it.
    pub hidden: Option<String>,
    /// Project scripts only; user scripts need no trust.
    pub trust: Option<ScriptTrust>,
    /// A trusted project script with `triggers` whose content has no schedule consent (#1357): it
    /// runs by hand, and its schedule waits for the consent.
    pub needs_schedule_consent: bool,
    /// The declared inputs, by name; a run asks for them first (#1094).
    pub inputs: Vec<ScriptInput>,
    /// The prompt uses `{file}`: a run needs a file.
    pub uses_file: bool,
    /// The prompt uses `{selection}`: a run needs selected text.
    pub uses_selection: bool,
}

/// One declared input of a script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptInput {
    pub name: String,
    pub description: Option<String>,
    pub default: Option<String>,
    pub required: bool,
}

/// The answer of `scripts_list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptList {
    /// `.agents/scripts` of the space's repository; `None` without a directory.
    pub project_dir: Option<String>,
    pub project_dir_exists: bool,
    pub user_dir: Option<String>,
    pub project: Vec<ScriptRow>,
    pub user: Vec<ScriptRow>,
    /// Directories that could not be read.
    pub errors: Vec<String>,
}

pub(crate) fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn row(entry: Entry) -> ScriptRow {
    let name = entry.name().to_owned();
    let mut inputs = Vec::new();
    let (mut uses_file, mut uses_selection) = (false, false);
    let (file, description, harness, triggers, errors) = match entry.script {
        Ok(s) => {
            // `{ schedule, timezone }` (ADR 0020); the library keeps the entries as written.
            let triggers = s
                .triggers
                .iter()
                .map(|t| {
                    let field = |key: &str| t.get(key).and_then(|v| v.as_str());
                    match (field("schedule"), field("timezone")) {
                        (Some(cron), Some(zone)) => format!("schedule {cron} ({zone})"),
                        (Some(cron), None) => format!("schedule {cron}"),
                        _ => "unknown trigger".to_owned(),
                    }
                })
                .collect();
            inputs = s
                .inputs
                .iter()
                .map(|(name, input)| ScriptInput {
                    name: name.clone(),
                    description: input.description.clone(),
                    default: input.default.clone(),
                    required: input.required,
                })
                .collect();
            let used = expand::placeholders(&s.prompt);
            uses_file = used.contains(&"file");
            uses_selection = used.contains(&"selection");
            (s.file, s.description, Some(s.harness), triggers, Vec::new())
        }
        Err(i) => {
            let errors = i.errors.iter().map(ToString::to_string).collect();
            (i.file, None, i.harness, Vec::new(), errors)
        }
    };
    ScriptRow {
        file_name: file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path: text(&file),
        name,
        description,
        harness,
        triggers,
        errors,
        hidden: None,
        trust: None,
        needs_schedule_consent: false,
        inputs,
        uses_file,
        uses_selection,
    }
}

/// The scripts of the repository that holds `space_dir` (none without it) and of `user_dir`.
pub fn list_scripts(
    space_dir: Option<&Path>,
    user_dir: Option<&Path>,
    trusted: &TrustedScripts,
) -> ScriptList {
    let root = space_dir.map(dir::project_root);
    let project_dir = root.as_ref().map(|r| r.join(dir::PROJECT_SCRIPTS));
    let mut list = ScriptList {
        project_dir: project_dir.as_deref().map(text),
        project_dir_exists: project_dir.as_deref().is_some_and(Path::is_dir),
        user_dir: user_dir.map(text),
        ..ScriptList::default()
    };
    let mut read = |project: Option<&Path>, user: Option<&Path>| {
        dir::list(project, user).unwrap_or_else(|e| {
            list.errors.push(e.to_string());
            Vec::new()
        })
    };
    let project = read(project_dir.as_deref(), None);
    let user = read(None, user_dir);
    // The library's precedence: what the merged list drops is hidden. A directory that cannot be
    // read is already reported above.
    let merged = dir::list(project_dir.as_deref(), user_dir).ok();
    let hidden_by = |entry: &Entry| -> Option<String> {
        let merged = merged.as_ref()?;
        let winner = merged.iter().find(|m| m.name() == entry.name())?;
        (winner.source == Source::Project).then(|| {
            format!(
                "Hidden: the project script {} has the same name and replaces it",
                row(winner.clone()).file_name
            )
        })
    };
    list.user = user
        .into_iter()
        .map(|entry| {
            let hidden = hidden_by(&entry);
            ScriptRow {
                hidden,
                ..row(entry)
            }
        })
        .collect();
    list.project = project
        .into_iter()
        .map(|entry| {
            let mut script = row(entry);
            if let Some(root) = &root {
                let relative = format!("{}/{}", dir::PROJECT_SCRIPTS, script.file_name);
                // A file that cannot be read matches no stored hash.
                let content = std::fs::read(&script.path).unwrap_or_default();
                let trust = script_trust(trusted, &text(root), &relative, &content);
                script.needs_schedule_consent = trust == ScriptTrust::Trusted
                    && !script.triggers.is_empty()
                    && script.errors.is_empty()
                    && !schedule_consent(trusted, &text(root), &relative, &content);
                script.trust = Some(trust);
            }
            script
        })
        .collect();
    list
}

/// The agent scripts for the space directory `dir` (`None`: no space, or one on another machine)
/// and of this user. Read only.
#[tauri::command]
pub async fn scripts_list(dir: Option<String>) -> Result<ScriptList, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let trusted = std::env::home_dir()
            .map(|home| trusted_scripts(&home))
            .unwrap_or_default();
        list_scripts(
            dir.as_deref().map(Path::new),
            dir::user_scripts_dir().as_deref(),
            &trusted,
        )
    })
    .await
    .map_err(|e| e.to_string())
}

/// The script directories of `space_dir` and the user.
fn watched_dirs(space_dir: Option<&Path>) -> Vec<PathBuf> {
    let project = space_dir.map(|d| dir::project_root(d).join(dir::PROJECT_SCRIPTS));
    project.into_iter().chain(dir::user_scripts_dir()).collect()
}

/// `path` with its deepest existing ancestor (or itself) resolved, as events carry resolved paths.
fn resolved(path: &Path) -> PathBuf {
    for ancestor in path.ancestors() {
        if let Ok(real) = ancestor.canonicalize() {
            return match path.strip_prefix(ancestor) {
                Ok(rest) if !rest.as_os_str().is_empty() => real.join(rest),
                _ => real,
            };
        }
    }
    path.to_owned()
}

/// What to watch for `target`: the directory and its parent when it exists (so that its removal is
/// seen), else its deepest existing ancestor, in which its parents appear.
fn watch_points(target: &Path) -> Vec<PathBuf> {
    if target.is_dir() {
        return [Some(target), target.parent()]
            .into_iter()
            .flatten()
            .map(Path::to_owned)
            .collect();
    }
    let existing = target.ancestors().skip(1).find(|a| a.is_dir());
    existing.map(Path::to_owned).into_iter().collect()
}

/// Whether a change of `path` can change what `target` holds: the directory, a file in it, or one
/// of its ancestors.
fn concerns(path: &Path, target: &Path) -> bool {
    target.starts_with(path) || path.parent() == Some(target)
}

enum Msg {
    Changed,
    Stop,
}

/// A running watch of the script directories; dropping it stops the thread and the watcher.
pub struct Handle {
    stop: Sender<Msg>,
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = self.stop.send(Msg::Stop);
    }
}

/// Watches what exists of `targets`, dropping the watches of `before`. Returns what is watched.
fn arm(watcher: &mut impl Watcher, targets: &[PathBuf], before: &[PathBuf]) -> Vec<PathBuf> {
    for path in before {
        // Fails for a removed directory, whose watch is gone already.
        let _ = watcher.unwatch(path);
    }
    let mut points: Vec<PathBuf> = targets.iter().flat_map(|t| watch_points(t)).collect();
    points.sort();
    points.dedup();
    points.retain(|p| watcher.watch(p, RecursiveMode::NonRecursive).is_ok());
    points
}

/// Calls `changed` after a file of one of the directories `targets` is added, changed or removed
/// (bursts coalesced). A directory that does not exist (yet) is followed through its ancestors.
pub fn watch(targets: &[PathBuf], changed: impl Fn() + Send + 'static) -> Option<Handle> {
    let targets: Vec<PathBuf> = targets.iter().map(|t| resolved(t)).collect();
    let (tx, rx) = mpsc::channel();
    let notifier = tx.clone();
    let filter = targets.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        // Reading a file is an access event: reacting to it would reload forever.
        if let Ok(event) = event
            && !matches!(event.kind, EventKind::Access(_))
            && event
                .paths
                .iter()
                .any(|p| filter.iter().any(|t| concerns(p, t)))
        {
            let _ = notifier.send(Msg::Changed);
        }
    })
    .ok()?;
    let mut armed = arm(&mut watcher, &targets, &[]);
    std::thread::spawn(move || {
        while let Ok(Msg::Changed) = rx.recv() {
            // A burst of writes becomes one call: wait until the channel is quiet for a moment.
            let mut stopped = false;
            loop {
                match rx.recv_timeout(Duration::from_millis(60)) {
                    Ok(Msg::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                        stopped = true;
                        break;
                    }
                    Ok(Msg::Changed) => {}
                    Err(mpsc::RecvTimeoutError::Timeout) => break,
                }
            }
            if stopped {
                break;
            }
            // Directories may have appeared or gone: watch them before the list is read again.
            armed = arm(&mut watcher, &targets, &armed);
            changed();
        }
    });
    Some(Handle { stop: tx })
}

/// The running watches by space directory (empty without one).
#[derive(Default)]
pub struct Watches(Mutex<HashMap<String, Handle>>);

/// Starts the watch for the space directory `dir`: a `scripts` event `{ dir }` follows each change
/// in its project scripts or the user scripts. Watching again replaces the watch. Read only.
#[tauri::command]
pub fn scripts_watch(app: AppHandle, watches: State<'_, Watches>, dir: Option<String>) {
    let key = dir.clone().unwrap_or_default();
    let name = dir.clone();
    let handle = watch(&watched_dirs(dir.as_deref().map(Path::new)), move || {
        let _ = app.emit("scripts", serde_json::json!({ "dir": name }));
    });
    if let Ok(mut map) = watches.0.lock() {
        match handle {
            Some(h) => map.insert(key, h),
            None => map.remove(&key),
        };
    }
}

/// Stops the watch of `dir`.
#[tauri::command]
pub fn scripts_unwatch(watches: State<'_, Watches>, dir: Option<String>) {
    if let Ok(mut map) = watches.0.lock() {
        map.remove(&dir.unwrap_or_default());
    }
}

#[path = "scripts_edit.rs"]
pub mod edit;

#[path = "scripts_run.rs"]
pub mod run;

#[path = "scripts_schedule.rs"]
pub mod schedule;

#[cfg(test)]
#[path = "scripts_tests.rs"]
mod tests;
