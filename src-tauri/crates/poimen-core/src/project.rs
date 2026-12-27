//! The project file `.poimen/config.json` at the repository root: `layout`, `setup`, `teardown`,
//! `verify` (`project_verify`), `commands[]` and `presets[]` (schema `docs/project-config.schema.json`). Parsing is tolerant:
//! an invalid entry is dropped with a warning naming file and key, the rest loads. Parsing runs
//! nothing; the only runner is [`run_teardown`] (child process, captured output). Callers must
//! pass `trust::gate` first.

use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use crate::layout::{Layout, TabLayout, parse_layout_value, parse_tabs_value};
pub use crate::project_env::{SetupPolicy, dir_env, setup_policy_of, workspace_env};
pub use crate::project_runner::SystemRunner;
use crate::project_verify::VerifyCommand;
use crate::tasks::Cmd;

/// The project file, relative to the repository root.
pub const PROJECT_FILE: &str = ".poimen/config.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Terminal,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectCommand {
    pub name: String,
    /// The command for the current platform.
    pub command: String,
    pub target: Target,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Preset {
    pub name: String,
    /// The panes of every tab in order (what trust lists and the clients that build panes read).
    pub layout: Layout,
    /// The tabs the preset builds: its one `panes[]` tab, or the `tabs[]` it names (#655).
    pub tabs: TabLayout,
    /// The file gave `tabs[]`, not `panes[]`: only `space.apply_layout` builds those.
    pub has_tabs: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ProjectConfig {
    pub layout: Option<Layout>,
    pub setup: Option<String>,
    pub setup_policy: SetupPolicy,
    pub teardown: Option<String>,
    /// `verify` with its policy and time limit (`project_verify`).
    pub verify: Option<VerifyCommand>,
    pub commands: Vec<ProjectCommand>,
    pub presets: Vec<Preset>,
    /// `tasks`: modes and `worktreeDir` that override the user's (merged by name).
    pub tasks: Option<crate::settings::TaskOverride>,
    /// `github.agentActions`: entries that override the user's by `id`.
    pub agent_actions: Vec<crate::agent_actions::Spec>,
    /// `github.leadingLabels`: replaces the user's list for this repository.
    pub leading_labels: Option<Vec<crate::leading_labels::LeadingLabel>>,
    /// `github.labelIcons`: entries that override the user's by label.
    pub label_icons: Vec<crate::label_icons::LabelIcon>,
    /// `worktree.copy`: ignored files copied into a new task worktree (`worktree_copy`, #1379).
    pub worktree_copy: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Loaded {
    pub config: ProjectConfig,
    pub warnings: Vec<String>,
}

/// Label of the pane that runs the `setup` command.
pub const SETUP_LABEL: &str = "setup";

/// The `setup` command of the project file for the current platform; `None` without one.
pub fn setup_of(project: Option<(&str, &str)>) -> Option<String> {
    let (path, text) = project?;
    parse(path, text, platform()).config.setup
}

/// Longest a teardown may run.
pub const TEARDOWN_TIMEOUT: Duration = Duration::from_secs(300);
/// Most output (stdout and stderr together) that is kept.
pub const OUTPUT_CAP: usize = 1024 * 1024;

/// How a command ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    /// Exit code; `None` when killed (timeout or signal).
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    /// Captured stdout and stderr, at most [`OUTPUT_CAP`] bytes.
    pub output: String,
    /// Output beyond the cap was dropped.
    pub truncated: bool,
}

impl RunResult {
    pub fn success(&self) -> bool {
        !self.timed_out && self.exit_code == Some(0)
    }

    /// One line plus the output, for a failed run.
    pub fn failure_text(&self) -> String {
        let head = if self.timed_out {
            "the teardown command timed out".to_owned()
        } else {
            match self.exit_code {
                Some(c) => format!("the teardown command failed (exit {c})"),
                None => "the teardown command was killed".to_owned(),
            }
        };
        if self.output.trim().is_empty() {
            head
        } else {
            format!("{head}\n{}", self.output.trim_end())
        }
    }
}

/// Starts a process and collects its result; faked in tests.
pub trait ProcessRunner {
    fn run(
        &self,
        argv: &[String],
        cwd: &Path,
        env: &std::collections::BTreeMap<String, String>,
        timeout: Duration,
        cap: usize,
    ) -> Result<RunResult, String>;
}

/// The argv that runs `command` through the user's shell: `$SHELL -lc` on Linux and macOS
/// (`/bin/sh` without `$SHELL`); on Windows `pwsh -NoProfile -Command`, else `powershell.exe`.
pub fn shell_argv(
    platform: &str,
    shell: Option<&str>,
    has_pwsh: bool,
    command: &str,
) -> Vec<String> {
    let v = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let mut argv = if platform == "windows" {
        v(&[
            if has_pwsh { "pwsh" } else { "powershell.exe" },
            "-NoProfile",
            "-Command",
        ])
    } else {
        v(&[shell.filter(|s| !s.is_empty()).unwrap_or("/bin/sh"), "-lc"])
    };
    argv.push(command.to_owned());
    argv
}

/// Whether `pwsh` is on the `PATH` of child processes.
pub(crate) fn has_pwsh() -> bool {
    crate::gui_path::resolve_program("pwsh", &crate::gui_path::child_path()).is_some()
}

/// The argv of a worktree cleanup command: an argv as it is, a shell line through `sh -c`, on
/// Windows through the PowerShell of [`shell_argv`].
pub(crate) fn cleanup_argv(platform: &str, has_pwsh: bool, command: &Cmd) -> Vec<String> {
    match command {
        Cmd::Argv(argv) => argv.clone(),
        Cmd::Shell(line) if platform == "windows" => shell_argv(platform, None, has_pwsh, line),
        Cmd::Shell(line) => vec!["sh".to_owned(), "-c".to_owned(), line.clone()],
    }
}

/// Runs the `teardown` `command` in `worktree` through the user's shell. The caller has passed
/// `trust::gate`.
pub fn run_teardown(
    runner: &dyn ProcessRunner,
    command: &str,
    worktree: &Path,
) -> Result<RunResult, String> {
    let argv = shell_argv(
        platform(),
        std::env::var("SHELL").ok().as_deref(),
        has_pwsh(),
        command,
    );
    let env = crate::project_env::teardown_env(worktree);
    runner.run(&argv, worktree, &env, TEARDOWN_TIMEOUT, OUTPUT_CAP)
}

/// Whether and how the teardown of a repository may run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TeardownPlan {
    /// The project file has no teardown for this platform.
    None,
    /// It has one, but the project file is not trusted: nothing runs.
    Untrusted,
    Run(String),
}

/// Decides through `trust::gate` (never asks here: no answer is passed) and reads the command
/// from the same `sources`.
pub fn teardown_plan(
    sources: &crate::trust::Sources,
    trusted: &std::collections::BTreeMap<String, String>,
) -> TeardownPlan {
    let (project, _) = sources.refs();
    let Some(command) = teardown_of(project) else {
        return TeardownPlan::None;
    };
    match crate::trust::gate(sources, trusted, None) {
        crate::trust::Gate::Run { .. } => TeardownPlan::Run(command),
        _ => TeardownPlan::Untrusted,
    }
}

/// What `project_teardown` (the palette entry) reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeardownReport {
    pub plan: &'static str,
    pub result: Option<RunResult>,
}

/// Runs the teardown of `plan` in `worktree`; `plan` is `none`, `untrusted` or `ran`.
pub fn teardown_now(
    runner: &dyn ProcessRunner,
    plan: &TeardownPlan,
    worktree: &Path,
) -> Result<TeardownReport, String> {
    Ok(match plan {
        TeardownPlan::None => TeardownReport {
            plan: "none",
            result: None,
        },
        TeardownPlan::Untrusted => TeardownReport {
            plan: "untrusted",
            result: None,
        },
        TeardownPlan::Run(command) => TeardownReport {
            plan: "ran",
            result: Some(run_teardown(runner, command, worktree)?),
        },
    })
}

/// The `teardown` command of the project file for the current platform; `None` without one.
pub fn teardown_of(project: Option<(&str, &str)>) -> Option<String> {
    let (path, text) = project?;
    parse(path, text, platform()).config.teardown
}

/// The platform key used in per-platform commands.
pub fn platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

/// A command value: a string, or an object picked by `platform` with `default` as fallback.
/// `Ok(None)` means nothing for this platform.
pub(crate) fn command_for(value: &Value, platform: &str) -> Result<Option<String>, String> {
    let text = |v: &Value| -> Result<String, String> {
        match v.as_str().map(str::trim) {
            Some(s) if !s.is_empty() => Ok(s.to_owned()),
            _ => Err("a command must be a non-empty string".to_owned()),
        }
    };
    match value {
        Value::String(_) => text(value).map(Some),
        Value::Object(map) => match map.get(platform).or_else(|| map.get("default")) {
            Some(v) => text(v).map(Some),
            None => Ok(None),
        },
        _ => Err("a command must be a string or an object".to_owned()),
    }
}

/// The unique, non-empty `name` of a list entry, or the warning to record.
pub fn entry_name(raw: &Value, names: &mut HashSet<String>) -> Result<String, String> {
    let name = raw["name"].as_str().map(str::trim).unwrap_or_default();
    if name.is_empty() {
        return Err("\"name\" is required".into());
    }
    if !names.insert(name.to_owned()) {
        return Err(format!("duplicate name \"{name}\""));
    }
    Ok(name.to_owned())
}

/// Parses the text of a project file for `platform`; `file` names it in warnings.
pub fn parse(file: &str, text: &str, platform: &str) -> Loaded {
    let mut out = Loaded::default();
    let data: Value = match serde_json::from_str(text) {
        Ok(v @ Value::Object(_)) => v,
        _ => {
            out.warnings
                .push(format!("{file}: invalid JSON (expected an object)"));
            return out;
        }
    };
    let warn = |out: &mut Loaded, key: &str, msg: String| {
        out.warnings.push(format!("{file}: {key}: {msg}"));
    };

    if !data["layout"].is_null() {
        // `panes[]` or `tabs[]`; the flattened panes are what trust lists.
        match parse_preset(&data["layout"]) {
            Ok((l, _)) => out.config.layout = Some(l),
            Err(e) => warn(&mut out, "layout", e),
        }
    }
    for key in ["setup", "teardown"] {
        if data[key].is_null() {
            continue;
        }
        match command_for(&data[key], platform) {
            Ok(Some(c)) => {
                if key == "setup" {
                    out.config.setup = Some(c);
                } else {
                    out.config.teardown = Some(c);
                }
            }
            Ok(None) => warn(&mut out, key, format!("no command for {platform}; skipped")),
            Err(e) => warn(&mut out, key, e),
        }
    }

    out.config.verify = crate::project_verify::parse(file, &data, platform, &mut out.warnings);

    match crate::project_env::parse_policy(&data["setupPolicy"]) {
        Ok(policy) => out.config.setup_policy = policy,
        Err(e) => warn(&mut out, "setupPolicy", e),
    }

    if !data["sandbox"]["secrets"].is_null() {
        let why = crate::sandbox_profile::SECRETS_USER_ONLY;
        warn(&mut out, "sandbox.secrets", format!("{why}; ignored"));
    }
    if !data["tasks"].is_null() {
        let mut warnings = Vec::new();
        let tasks = crate::settings::parse_tasks(&data["tasks"], "ignored", &mut warnings);
        out.warnings
            .extend(warnings.into_iter().map(|w| format!("{file}: {w}")));
        if tasks.modes.is_some() || tasks.worktree_dir.is_some() {
            out.config.tasks = Some(tasks);
        }
    }

    if !data["github"]["agentActions"].is_null() {
        let mut warnings = Vec::new();
        out.config.agent_actions = crate::agent_actions::parse(
            &data["github"]["agentActions"],
            "github.agentActions",
            &mut warnings,
        );
        out.warnings
            .extend(warnings.into_iter().map(|w| format!("{file}: {w}")));
    }
    let labels = crate::label_icons::parse_project(&data["github"], file, &mut out.warnings);
    (out.config.leading_labels, out.config.label_icons) = labels;

    match &data["worktree"]["copy"] {
        Value::Null => {}
        Value::Array(list) => {
            for (i, raw) in list.iter().enumerate() {
                match raw.as_str().map(str::trim).filter(|p| !p.is_empty()) {
                    Some(p) => out.config.worktree_copy.push(p.to_owned()),
                    None => warn(
                        &mut out,
                        &format!("worktree.copy[{i}]"),
                        "expected a path or glob".into(),
                    ),
                }
            }
        }
        _ => warn(&mut out, "worktree.copy", "expected a list".into()),
    }

    for key in ["schedules", "runners"] {
        if !data[key].is_null() {
            let msg = format!("ignored; {key} are read from your user config only");
            warn(&mut out, key, msg);
        }
    }

    let mut names: HashSet<String> = HashSet::new();
    match &data["commands"] {
        Value::Null => {}
        Value::Array(list) => {
            for (i, raw) in list.iter().enumerate() {
                let key = format!("commands[{i}]");
                let name = match entry_name(raw, &mut names) {
                    Ok(n) => n,
                    Err(e) => {
                        warn(&mut out, &key, e);
                        continue;
                    }
                };
                let target = match raw["target"].as_str() {
                    Some("terminal") => Target::Terminal,
                    Some("agent") => Target::Agent,
                    _ => {
                        let msg = format!("\"{name}\": target must be \"terminal\" or \"agent\"");
                        warn(&mut out, &key, msg);
                        continue;
                    }
                };
                match command_for(&raw["command"], platform) {
                    Ok(Some(command)) => out.config.commands.push(ProjectCommand {
                        name,
                        command,
                        target,
                    }),
                    Ok(None) => {
                        let msg = format!("\"{name}\": no command for {platform}; skipped");
                        warn(&mut out, &key, msg);
                    }
                    Err(e) => warn(&mut out, &key, format!("\"{name}\": {e}")),
                }
            }
        }
        _ => warn(&mut out, "commands", "expected a list".into()),
    }

    let mut names: HashSet<String> = HashSet::new();
    match &data["presets"] {
        Value::Null => {}
        Value::Array(list) => {
            for (i, raw) in list.iter().enumerate() {
                let key = format!("presets[{i}]");
                let name = match entry_name(raw, &mut names) {
                    Ok(n) => n,
                    Err(e) => {
                        warn(&mut out, &key, e);
                        continue;
                    }
                };
                match parse_preset(raw) {
                    Ok((layout, tabs)) => out.config.presets.push(Preset {
                        name,
                        layout,
                        tabs,
                        has_tabs: raw.get("tabs").is_some(),
                    }),
                    Err(e) => warn(&mut out, &key, format!("\"{name}\": {e}")),
                }
            }
        }
        _ => warn(&mut out, "presets", "expected a list".into()),
    }
    out
}

/// A preset: `panes[]` (one tab) or `tabs[]` of the named-layout shape (#655).
pub fn parse_preset(raw: &Value) -> Result<(Layout, TabLayout), String> {
    if raw.get("tabs").is_some() {
        let (tabs, _) = parse_tabs_value(raw)?;
        Ok((
            Layout {
                panes: tabs.panes(),
            },
            tabs,
        ))
    } else {
        let layout = parse_layout_value(raw)?;
        let tabs = layout.to_tabs();
        Ok((layout, tabs))
    }
}

/// Loads `<repo_root>/.poimen/config.json`; a missing file is an empty config without warnings.
pub fn load(repo_root: &str) -> Loaded {
    let path = Path::new(repo_root).join(PROJECT_FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => parse(&path.to_string_lossy(), &text, platform()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Loaded::default(),
        Err(e) => Loaded {
            warnings: vec![format!("{}: {e}", path.to_string_lossy())],
            ..Loaded::default()
        },
    }
}

/// A palette entry of the project file, as the frontend lists it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CommandInfo {
    pub name: String,
    pub target: Target,
}

/// What the palette offers for a repository: names only, nothing runs. `locked` while the project
/// file is not trusted (running an entry then asks first).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Entries {
    pub commands: Vec<CommandInfo>,
    pub presets: Vec<String>,
    pub locked: bool,
}

/// The `commands[]` and `presets[]` of the project file in `sources`, and whether `trust::gate`
/// would ask (never asks here: no answer is passed).
pub fn entries(
    sources: &crate::trust::Sources,
    trusted: &std::collections::BTreeMap<String, String>,
) -> Entries {
    let Some((path, text)) = &sources.project else {
        return Entries::default();
    };
    let config = parse(path, text, platform()).config;
    Entries {
        commands: config
            .commands
            .iter()
            .map(|c| CommandInfo {
                name: c.name.clone(),
                target: c.target,
            })
            .collect(),
        presets: config.presets.iter().map(|p| p.name.clone()).collect(),
        locked: matches!(
            crate::trust::gate(sources, trusted, None),
            crate::trust::Gate::Ask(_)
        ),
    }
}

/// The entry the user picked in the palette.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Entry {
    Command { name: String },
    Preset { name: String },
}

/// What running an entry did.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum EntryOutcome {
    /// A terminal tab or a preset tab was created.
    Done,
    /// An `agent` command: the caller sends `command` as a prompt to the space's agent.
    Agent { command: String },
    /// Not trusted yet; nothing ran. The answer comes back as the `decision` of the next call.
    Ask { request: crate::trust::TrustRequest },
    /// The user chose "Run without project commands": nothing ran.
    Declined,
    /// The file no longer lists the entry.
    Missing,
}

#[cfg(test)]
#[path = "project_tests.rs"]
mod tests;
