//! Start a runner from the app (#746): the user's explicit action opens a tab named
//! `deliver <target>` in the space of the repository and types the command of one of the user's
//! `runners` into it. poimen is only the launcher; the runner starts its agent sessions itself.
//! The webview names the runner, its command comes from the user's settings. The arguments are
//! built here from validated values (never concatenated from free text) and quoted for the shell
//! of the terminal with `poimen_client::agent::command_line`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use poimen_client::agent::{ShellKind, command_line};
use serde::{Deserialize, Serialize};

use crate::backend::TerminalBackend;
use crate::settings::runs_setting::{Runner, TargetKind};
use crate::trust::{self, Decision, Gate, Sources, TrustRequest};

/// What the runner works on.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Target {
    /// The title of the milestone.
    Milestone { name: String },
    /// `12 15`.
    Issues { numbers: Vec<u64> },
}

/// The dialog's values, as the webview sends them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    /// The name of the entry in `runners`; `None` asks for a plan without one (agent with prompt).
    #[serde(default)]
    pub runner: Option<String>,
    pub target: Target,
    /// Adds the `watchArgs` of the runner.
    #[serde(default)]
    pub watch: bool,
}

/// The runner `request` names, which must take its target.
fn runner_of<'a>(runners: &'a [Runner], request: &Request) -> Result<&'a Runner, String> {
    let name = request.runner.as_deref().ok_or("no runner is chosen")?;
    let runner = runners
        .iter()
        .find(|r| r.name == name)
        .ok_or_else(|| format!("no runner named \"{name}\" in the settings"))?;
    let (kind, what) = match request.target {
        Target::Milestone { .. } => (TargetKind::Milestone, "a milestone"),
        Target::Issues { .. } => (TargetKind::Issues, "issues"),
    };
    if !runner.targets.contains(&kind) {
        return Err(format!("the runner \"{name}\" does not take {what}"));
    }
    Ok(runner)
}

/// The arguments after the program of `runner` for `request`, or why a value is rejected.
pub fn args(runner: &Runner, request: &Request) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = runner.command.iter().skip(1).cloned().collect();
    match &request.target {
        Target::Milestone { name } => {
            let name = name.trim();
            if name.is_empty() || name.chars().any(char::is_control) {
                return Err(
                    "a milestone title must not be empty or have control characters".into(),
                );
            }
            out.push(name.to_owned());
        }
        Target::Issues { numbers } => {
            if numbers.is_empty() || numbers.contains(&0) {
                return Err("an issue number must be a positive number".into());
            }
            out.extend(numbers.iter().map(u64::to_string));
        }
    }
    if request.watch {
        out.extend(runner.watch_args.iter().cloned());
    }
    Ok(out)
}

/// The name of the tab: `deliver <title>` or `deliver #12,#15`.
pub fn tab_name(request: &Request) -> String {
    match &request.target {
        Target::Milestone { name } => format!("deliver {name}"),
        Target::Issues { numbers } => {
            let list: Vec<String> = numbers.iter().map(|n| format!("#{n}")).collect();
            format!("deliver {}", list.join(","))
        }
    }
}

/// The command line to type, quoted for a shell of `kind`; `program` is where it was found.
pub fn line(
    runner: &Runner,
    request: &Request,
    program: Option<&Path>,
    kind: ShellKind,
) -> Result<String, String> {
    let args = args(runner, request)?;
    if let (Target::Milestone { name }, Some(program)) = (&request.target, program)
        && !survives_batch(program, name.trim())
    {
        return Err(format!(
            "{} is a batch file, which cannot take this milestone title safely",
            program.display()
        ));
    }
    command_line(&runner.command[0], &args, kind)
        .ok_or_else(|| "cmd.exe cannot take the command line; use PowerShell".to_owned())
}

/// Whether `arg` reaches `program` as it is. cmd.exe parses the arguments of a batch file again
/// after PowerShell, which wraps only an argument with a space in double quotes: `a&calc` would
/// start `calc`.
fn survives_batch(program: &Path, arg: &str) -> bool {
    let batch = program
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    !batch
        || !(arg.contains(['"', '%'])
            || (arg.contains(['&', '|', '<', '>', '^']) && !arg.contains(' ')))
}

/// The kind of the shell a new local terminal runs (`poimen-server`'s default shell).
fn local_shell() -> ShellKind {
    if cfg!(windows) {
        return ShellKind::PowerShell;
    }
    ShellKind::of(&std::env::var("SHELL").unwrap_or_default())
}

/// The file of the program of `runner`: looked up in `path`, or the absolute path of its command.
fn program_in(runner: &Runner, path: &str) -> Option<PathBuf> {
    poimen_core::gui_path::resolve_program(&runner.command[0], path).filter(|p| p.is_file())
}

/// Refuses a start while the user turned Deliver off (`deliver.enabled: false`). Automatic is not
/// refused here: without the command `start` answers `Missing`.
fn check_enabled(enabled: Option<bool>) -> Result<(), String> {
    if enabled == Some(false) {
        return Err("Deliver is turned off (setting deliver.enabled)".into());
    }
    Ok(())
}

/// `deliver.base` of `<root>/.agents/config.json`: the base branch of the work, if set.
pub fn configured_base(root: &str) -> Option<String> {
    let text = std::fs::read_to_string(Path::new(root).join(".agents/config.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let base = json.get("deliver")?.get("base")?.as_str()?.trim();
    (!base.is_empty()).then(|| base.to_owned())
}

/// The base branch of the work in the repository at `root`: `deliver.base`, else
/// `release/next` when `origin` has it, else the default branch of `origin`; `None` when git
/// knows neither.
pub fn loop_base(root: &str) -> Option<String> {
    configured_base(root).or_else(|| {
        let base = poimen_core::git::base_ref(root)?;
        Some(base.strip_prefix("origin/").unwrap_or(&base).to_owned())
    })
}

/// What the dialog shows before anything starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plan {
    /// The program of the runner is installed; `false` without a runner.
    pub available: bool,
    /// The base branch of the work (`loop_base`); `None` when it cannot be told.
    pub base: Option<String>,
    /// The exact command line, empty without a runner and while a value is rejected.
    pub command: String,
    /// The first rejected value, if any.
    pub error: Option<String>,
    pub tab: String,
}

/// The plan for `request` in the repository of `dir`. Read-only.
pub fn plan(dir: &str, runners: &[Runner], request: &Request, path: &str, kind: ShellKind) -> Plan {
    let root = poimen_core::git::toplevel(dir).unwrap_or_else(|| dir.to_owned());
    let mut plan = Plan {
        available: false,
        base: loop_base(&root),
        command: String::new(),
        error: None,
        tab: tab_name(request),
    };
    if request.runner.is_none() {
        return plan;
    }
    let line = runner_of(runners, request).and_then(|runner| {
        let program = program_in(runner, path);
        plan.available = program.is_some();
        line(runner, request, program.as_deref(), kind)
    });
    match line {
        Ok(command) => plan.command = command,
        Err(e) => plan.error = Some(e),
    }
    plan
}

/// What a start answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Outcome {
    /// The tab exists and the command is typed.
    Started { terminal_id: String },
    /// The project file is not trusted; nothing was started.
    Ask { request: TrustRequest },
    /// The user declined the trust.
    Declined,
    /// The program of the runner is not installed; nothing was started.
    Missing,
}

/// Starts the runner in a new tab of the space `space_id`. The project file goes through
/// `trust::gate` first (a runner can run code of the project); `persist(hash)` stores a fresh
/// trust. Nothing is started without the program on `path`.
#[allow(clippy::too_many_arguments)]
pub fn start(
    enabled: Option<bool>,
    backend: &dyn TerminalBackend,
    sources: &Sources,
    trusted: &BTreeMap<String, String>,
    decision: Option<&Decision>,
    persist: &dyn Fn(&str) -> Result<(), String>,
    path: &str,
    kind: ShellKind,
    space_id: &str,
    dir: &str,
    runners: &[Runner],
    request: &Request,
) -> Result<Outcome, String> {
    check_enabled(enabled)?;
    let runner = runner_of(runners, request)?;
    let program = program_in(runner, path);
    let command = line(runner, request, program.as_deref(), kind)?;
    if program.is_none() {
        return Ok(Outcome::Missing);
    }
    match trust::gate(sources, trusted, decision) {
        Gate::Ask(request) => return Ok(Outcome::Ask { request }),
        Gate::Strip => return Ok(Outcome::Declined),
        Gate::Run { store } => {
            if let Some(hash) = store {
                persist(&hash)?;
            }
        }
    }
    let pane = backend
        .create_terminal(space_id, Some(dir))?
        .ok_or("the backend did not report the new tab")?;
    backend.rename_terminal(&pane, Some(&tab_name(request)))?;
    backend.send_input(&pane, &command)?;
    Ok(Outcome::Started { terminal_id: pane })
}

/// The plan of the dialog for the repository of `dir`.
#[tauri::command]
pub async fn deliver_plan(dir: String, request: Request) -> Result<Plan, String> {
    tauri::async_runtime::spawn_blocking(move || {
        plan(
            &dir,
            &crate::commands::settings::get_settings().runs.runners,
            &request,
            &poimen_core::gui_path::child_path(),
            local_shell(),
        )
    })
    .await
    .map_err(|e| e.to_string())
}

/// Starts the runner in a new tab of the space `space_id` (a user action, from the dialog).
#[tauri::command]
pub async fn deliver_start(
    backend: tauri::State<'_, crate::Shared>,
    space_id: String,
    dir: String,
    request: Request,
    decision: Option<Decision>,
) -> Result<Outcome, String> {
    crate::on_backend(backend.inner(), move |b| {
        let root = poimen_core::git::toplevel(&dir).unwrap_or_else(|| dir.clone());
        let sources = Sources::read(&root);
        let home = crate::home_dir();
        let settings = crate::commands::settings::get_settings();
        let trusted = settings.trusted_projects;
        let persist = |hash: &str| -> Result<(), String> {
            let home = home.as_deref().ok_or("the home directory is not known")?;
            crate::settings::trust_project(home, &sources.root, hash)
        };
        start(
            settings.deliver_enabled,
            b,
            &sources,
            &trusted,
            decision.as_ref(),
            &persist,
            &poimen_core::gui_path::child_path(),
            local_shell(),
            &space_id,
            &dir,
            &settings.runs.runners,
            &request,
        )
    })
    .await
}

#[cfg(test)]
#[path = "deliver_start_tests.rs"]
mod tests;
