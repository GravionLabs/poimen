//! The agent scripts of a space (ADR 0019): the project's `.agents/scripts/*.md`, its gh-aw
//! workflows of `.github/workflows/*.md` (ADR 0038) and the user's scripts, listed through the runner's library (`agent-scripts`, never a parser of poimen's own),
//! and a watch that says when a file of either directory changed. The writes are in
//! `scripts_edit.rs`; nothing here runs a script.

use agent_scripts::dir::{self, Entry, Source};
use agent_scripts::expand;
use agent_scripts::format::Kind;
use poimen_core::gh_aw;
use poimen_core::gh_aw_events;
use poimen_core::github_triggers;
use poimen_core::script_trust::{
    ScriptTrust, TrustedScripts, schedule_consent, script_trust, trusted_scripts,
};
use poimen_protocol::ScriptEventKind;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub use poimen_core::script_watch::{Handle, resolved, watch};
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
    /// One text per trigger: `schedule <cron> (<time zone>)`, or `github <words>` (#1842).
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
    /// A script of a machine with a GitHub trigger: why that trigger is not registered (#1842).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub github_reason: Option<String>,
    /// The tools of the script a triggered run does not get (#1358): the ones the harness's
    /// triggered list leaves out. Empty without `triggers`, and for a harness with no such list.
    pub dropped_tools: Vec<String>,
    /// The declared inputs, by name; a run asks for them first (#1094).
    pub inputs: Vec<ScriptInput>,
    /// The prompt uses `{file}`: a run needs a file.
    pub uses_file: bool,
    /// The prompt uses `{selection}`: a run needs selected text.
    pub uses_selection: bool,
    /// A gh-aw workflow of `.github/workflows/` (ADR 0038): run with the place `workflows`, never
    /// edited here.
    pub gh_aw: bool,
    /// A gh-aw workflow with its compiled `<name>.lock.yml` beside it, which GitHub Actions runs.
    pub compiled: bool,
    /// What a local run of the workflow does not do: the library's warnings, then poimen's own.
    pub notices: Vec<String>,
    /// The prompt reads `${{ github.* }}`: a run needs an issue or pull request.
    pub needs_event: bool,
    /// A gh-aw workflow with a schedule: the sandbox profile of its triggered runs
    /// (`triggers.workflowSandbox`, ADR 0044).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<String>,
    /// The `sandbox` of the frontmatter as written (ADR 0044), for the settings page; a gh-aw
    /// workflow's key is gh-aw's, not ours.
    #[serde(skip)]
    pub declared_sandbox: Option<String>,
    /// Why the workflow does not run on an issue; `None` when it can.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue_refusal: Option<String>,
    /// Why the workflow does not run on a pull request; `None` when it can.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pull_refusal: Option<String>,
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

/// The entries of `tools` whose tool the triggered list of the harness does not hold (ADR 0020
/// "Tools of a triggered run"). A rule that only narrows a listed tool is the runner's to judge.
fn dropped_tools_of(harness: &str, tools: &[String]) -> Vec<String> {
    let config = dir::user_config_dir().map(|d| d.join("config.json"));
    let Ok(found) = agent_scripts::harness::find(harness, &[], config.as_deref()) else {
        return Vec::new();
    };
    let Some(limits) = found.triggered else {
        return Vec::new();
    };
    tools
        .iter()
        .filter(|entry| {
            let name = entry.split('(').next().unwrap_or(entry);
            !limits
                .read_tools
                .iter()
                .chain(&limits.write_tools)
                .any(|t| t == name)
        })
        .cloned()
        .collect()
}

fn row(entry: Entry) -> ScriptRow {
    let name = entry.name().to_owned();
    let is_gh_aw = entry.kind == Kind::GhAw;
    let (mut notices, mut needs_event) = (Vec::new(), false);
    let (mut issue_refusal, mut pull_refusal) = (None, None);
    let mut inputs = Vec::new();
    let (mut uses_file, mut uses_selection) = (false, false);
    let mut dropped_tools = Vec::new();
    let mut declared_sandbox = None;
    let (file, description, harness, triggers, errors) = match entry.script {
        Ok(mut s) => {
            schedule::with_gh_aw_triggers(&mut s);
            // `{ schedule, timezone }` (ADR 0020); the library keeps the entries as written.
            let triggers: Vec<String> = s
                .triggers
                .iter()
                .map(|t| {
                    let github = serde_json::to_value(t).ok();
                    let event = github.as_ref().filter(|_| is_gh_aw);
                    if let Some(text) = event.and_then(gh_aw_events::list_text) {
                        return text;
                    }
                    if let Some(text) = github.as_ref().and_then(github_triggers::list_text) {
                        return text;
                    }
                    let field = |key: &str| t.get(key).and_then(|v| v.as_str());
                    match (field("schedule"), field("timezone")) {
                        (Some(cron), Some(zone)) => format!("schedule {cron} ({zone})"),
                        (Some(cron), None) => format!("schedule {cron}"),
                        _ => "unknown trigger".to_owned(),
                    }
                })
                .collect();
            if !triggers.is_empty() {
                dropped_tools = dropped_tools_of(&s.harness, &s.tools);
            }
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
            needs_event = used.iter().any(|p| expand::EVENT_EXPRESSIONS.contains(p));
            declared_sandbox = (s.extra.get("sandbox").filter(|_| !is_gh_aw))
                .map(|v| v.as_str().unwrap_or("?").to_owned());
            if is_gh_aw {
                issue_refusal = run::event::refusal(&s.prompt, ScriptEventKind::Issue);
                pull_refusal = run::event::refusal(&s.prompt, ScriptEventKind::PullRequest);
                let safe_outputs = s
                    .extra
                    .get("safe-outputs")
                    .and_then(|v| serde_json::to_value(v).ok());
                notices = gh_aw::notices(
                    s.warnings.iter().map(ToString::to_string),
                    safe_outputs.as_ref(),
                    gh_aw::Place::Local,
                );
            }
            (s.file, s.description, Some(s.harness), triggers, Vec::new())
        }
        Err(i) => {
            let errors = i.errors.iter().map(ToString::to_string).collect();
            (i.file, None, i.harness, Vec::new(), errors)
        }
    };
    let compiled = is_gh_aw && file.with_extension("lock.yml").is_file();
    ScriptRow {
        compiled,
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
        github_reason: None,
        dropped_tools,
        inputs,
        uses_file,
        uses_selection,
        gh_aw: is_gh_aw,
        notices,
        needs_event,
        sandbox: None,
        declared_sandbox,
        issue_refusal,
        pull_refusal,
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
    let mut read = |root: Option<&Path>, user: Option<&Path>| {
        dir::list_root(root, user).unwrap_or_else(|e| {
            list.errors.push(e.to_string());
            Vec::new()
        })
    };
    // With its gh-aw workflows (ADR 0038); a name a script and a workflow share is invalid in both.
    let project = read(root.as_deref(), None);
    let user = read(None, user_dir);
    // The library's precedence: what the merged list drops is hidden. A directory that cannot be
    // read is already reported above.
    let merged = dir::list_root(root.as_deref(), user_dir).ok();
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
                let directory = if script.gh_aw {
                    dir::GH_AW_WORKFLOWS
                } else {
                    dir::PROJECT_SCRIPTS
                };
                let relative = format!("{directory}/{}", script.file_name);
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
        let mut list = list_scripts(
            dir.as_deref().map(Path::new),
            dir::user_scripts_dir().as_deref(),
            &trusted,
        );
        if let Some(home) = std::env::home_dir() {
            record_sandboxes(&mut list, &home);
        }
        list
    })
    .await
    .map_err(|e| e.to_string())
}

/// Sets the sandbox profile the user config under `home` records for each scheduled workflow.
pub fn record_sandboxes(list: &mut ScriptList, home: &Path) {
    let config = std::fs::read_to_string(poimen_core::settings::config_path(home))
        .ok()
        .and_then(|text| poimen_core::jsonc::from_str(&text).ok())
        .unwrap_or_default();
    let schedules = poimen_core::schedules::parse(&config, Some(home), &mut Vec::new());
    // `<root>/.agents/scripts`.
    let Some(root) = (list.project_dir.as_deref())
        .and_then(|d| Path::new(d).ancestors().nth(2))
        .map(text)
    else {
        return;
    };
    for script in list.project.iter_mut() {
        if script.gh_aw && !script.triggers.is_empty() {
            let path = format!("{}/{}", dir::GH_AW_WORKFLOWS, script.file_name);
            script.sandbox = Some(schedules.sandbox(&root, &path).to_owned());
        }
    }
}

/// The script directories of `space_dir` and the user.
fn watched_dirs(space_dir: Option<&Path>) -> Vec<PathBuf> {
    let root = space_dir.map(dir::project_root);
    let project = root
        .iter()
        .flat_map(|r| [r.join(dir::PROJECT_SCRIPTS), r.join(dir::GH_AW_WORKFLOWS)]);
    project.chain(dir::user_scripts_dir()).collect()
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

#[path = "scripts_remote.rs"]
pub mod remote;

#[path = "scripts_safe_outputs.rs"]
pub mod safe_outputs;

#[cfg(test)]
#[path = "scripts_tests.rs"]
mod tests;
