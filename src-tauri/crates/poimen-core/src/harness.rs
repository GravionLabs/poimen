//! Agent harnesses (`harnesses` in `config.json`): how an agent CLI is started, with which model
//! and prompt. Templates expand per argv element and never go through a shell, so a prompt with
//! spaces, quotes, `$()`, `;` or newlines stays one argument. `settings.rs` resolves the config.

// The expansion is consumed by the task start (a later PBI); until then only tests call it.
#![allow(dead_code)]

use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::gui_path;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Harness {
    pub id: String,
    /// The program and its fixed arguments.
    pub command: Vec<String>,
    /// Appended when a model is chosen; `{model}` is replaced inside an element.
    pub model_args: Vec<String>,
    /// Appended for a prompt; `{prompt}` is replaced inside an element.
    pub prompt_args: Vec<String>,
    /// Appended once per directory the agent must reach outside its cwd (a worktree of a
    /// multi-repo task, ADR 0029); `{dir}` is replaced inside an element. Empty: the harness
    /// cannot add a directory, the agent sees only its cwd.
    pub add_dir_args: Vec<String>,
    pub models: Vec<String>,
    pub default_model: Option<String>,
    /// Text typed at the agent's prompt to end its session (`/exit`); none when unset.
    pub exit_input: Option<String>,
    /// Bytes typed while the agent works to stop its turn (Esc, `"\u001b"` in the config), as they
    /// are, without Enter (ADR 0033, #1628). None: the server never interrupts the agent.
    pub interrupt_input: Option<String>,
    /// Appended to `command` to resume a session; `{session}` is replaced inside an element.
    /// Empty: the harness cannot resume.
    pub resume_args: Vec<String>,
    /// Appended to `command` for a headless one-shot call that prints its answer and exits;
    /// `{prompt}` is replaced inside an element. Without `print_stdin`, no `{prompt}` means the
    /// harness cannot be called headless.
    pub print_args: Vec<String>,
    /// The headless call reads the prompt from stdin; `print_args` then carry no `{prompt}`.
    pub print_stdin: bool,
    /// The agent runs a skill typed as `/<skill>` at its prompt (Claude Code, Copilot CLI); the
    /// palette sends the skills of a repository only to such agents.
    pub slash_skills: bool,
    /// The user-level skill directory of the agent (`~` is the home directory); `poimen skills
    /// install` writes its stubs there (#1345). None: the agent takes no installed skills.
    pub skills_dir: Option<String>,
    /// The environment variable that points the CLI at the configuration directory of an account
    /// (`CLAUDE_CONFIG_DIR`, ADR 0031, #1351). None: the harness takes no account.
    pub account_env: Option<String>,
}

/// A harness with whether its program was found on the `PATH` of a child.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessInfo {
    #[serde(flatten)]
    pub harness: Harness,
    pub available: bool,
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

/// The key that stops a working turn in Claude Code and Codex CLI.
const ESC: &str = "\u{1b}";

/// Whether the agent of `kind` reports for the first time when its first turn begins, not when
/// the program starts: Codex CLI runs its `SessionStart` hooks then, so nothing reports after a
/// resume until the user sends a prompt.
pub fn reports_with_first_turn(kind: &str) -> bool {
    kind == "codex"
}

/// The built-in harnesses. The Copilot CLI lists no models in `copilot --help` (it documents
/// `--model <model>` and `auto`, and uses `gpt-5.4` in its examples), so those are the defaults.
/// opencode names models `provider/model` and which exist depends on the user's providers, so it
/// lists none. It does not take the skills of a repository as `/<skill>`.
pub fn default_harnesses() -> Vec<Harness> {
    vec![
        Harness {
            id: "claude".into(),
            command: strings(&["claude"]),
            model_args: strings(&["--model", "{model}"]),
            prompt_args: strings(&["{prompt}"]),
            // `--add-dir` takes several values; the `=` form takes one, so a prompt after it
            // stays the prompt.
            add_dir_args: strings(&["--add-dir={dir}"]),
            models: strings(&["opus", "sonnet", "haiku"]),
            default_model: None,
            exit_input: Some("/exit".into()),
            interrupt_input: Some(ESC.into()),
            resume_args: strings(&["--resume", "{session}"]),
            print_args: strings(&["-p"]),
            print_stdin: true,
            slash_skills: true,
            skills_dir: Some("~/.claude/skills".into()),
            account_env: Some("CLAUDE_CONFIG_DIR".into()),
        },
        Harness {
            id: "copilot".into(),
            command: strings(&["copilot"]),
            model_args: strings(&["--model", "{model}"]),
            prompt_args: strings(&["-i", "{prompt}"]),
            add_dir_args: strings(&["--add-dir={dir}"]),
            models: strings(&["auto", "gpt-5.4"]),
            default_model: None,
            exit_input: Some("/exit".into()),
            // Its reference wants Esc pressed twice; whether two in one write count is not verified.
            interrupt_input: None,
            resume_args: strings(&["--resume", "{session}"]),
            print_args: strings(&["-s"]),
            print_stdin: true,
            slash_skills: true,
            skills_dir: Some("~/.copilot/skills".into()),
            account_env: None,
        },
        Harness {
            id: "opencode".into(),
            command: strings(&["opencode"]),
            model_args: strings(&["--model", "{model}"]),
            prompt_args: strings(&["--prompt", "{prompt}"]),
            // opencode has no option for another directory (`opencode --help`): it sees its cwd.
            add_dir_args: Vec::new(),
            models: Vec::new(),
            default_model: None,
            exit_input: Some("/exit".into()),
            // One Esc does not stop it (opencode wants two).
            interrupt_input: None,
            resume_args: strings(&["--session", "{session}"]),
            print_args: strings(&["run"]),
            print_stdin: true,
            slash_skills: false,
            // opencode reads global skills from `~/.config/opencode/skills/<name>/SKILL.md`.
            skills_dir: Some("~/.config/opencode/skills".into()),
            account_env: None,
        },
        // Codex CLI (#1380): the prompt is the positional argument, `exec` is its one-shot mode.
        // `resume <id>` is a subcommand, appended to the command like the options of the others.
        // No skill folder poimen knows.
        Harness {
            id: "codex".into(),
            command: strings(&["codex"]),
            model_args: strings(&["--model", "{model}"]),
            prompt_args: strings(&["{prompt}"]),
            add_dir_args: Vec::new(),
            models: Vec::new(),
            default_model: None,
            exit_input: Some("/exit".into()),
            interrupt_input: Some(ESC.into()),
            resume_args: strings(&["resume", "{session}"]),
            print_args: strings(&["exec", "-"]),
            print_stdin: true,
            slash_skills: false,
            skills_dir: None,
            account_env: None,
        },
        // Gemini CLI (#1381): offered only when `gemini` resolves. Its hooks are an agent kind of
        // poimen-server (`gemini.rs`); it is not seeded into the first-run layout (ADR 0022).
        Harness {
            id: "gemini".into(),
            command: strings(&["gemini"]),
            model_args: strings(&["--model", "{model}"]),
            prompt_args: strings(&["--prompt-interactive", "{prompt}"]),
            // No option for another directory is documented: it sees its cwd.
            add_dir_args: Vec::new(),
            models: Vec::new(),
            default_model: None,
            exit_input: Some("/quit".into()),
            // Not verified.
            interrupt_input: None,
            resume_args: Vec::new(),
            // Without a TTY on stdin it runs headless on what it reads there.
            print_args: Vec::new(),
            print_stdin: true,
            slash_skills: false,
            skills_dir: None,
            account_env: None,
        },
    ]
}

fn string_list(value: &Value) -> Option<Vec<String>> {
    value
        .as_array()?
        .iter()
        .map(|v| v.as_str().map(str::to_owned))
        .collect()
}

fn optional_list(obj: &serde_json::Map<String, Value>, key: &str) -> Result<Vec<String>, String> {
    match obj.get(key) {
        None => Ok(Vec::new()),
        Some(v) => string_list(v).ok_or_else(|| format!("{key} must be an array of strings")),
    }
}

fn parse_one(id: &str, value: &Value) -> Result<Harness, String> {
    let obj = value.as_object().ok_or("must be an object")?;
    let command = obj
        .get("command")
        .and_then(string_list)
        .filter(|c| c.first().is_some_and(|p| !p.trim().is_empty()))
        .ok_or("command must be a non-empty array of strings")?;
    let default_model = match obj.get("defaultModel") {
        None => None,
        Some(Value::String(m)) if !m.trim().is_empty() => Some(m.clone()),
        Some(_) => return Err("defaultModel must be a non-empty string".into()),
    };
    let typed = |key: &str| match obj.get(key) {
        None => Ok(None),
        Some(Value::String(m)) if !m.trim().is_empty() => Ok(Some(m.clone())),
        Some(_) => Err(format!("{key} must be a non-empty string")),
    };
    let print_args = optional_list(obj, "printArgs")?;
    let print_stdin = match obj.get("printStdin") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err("printStdin must be a boolean".into()),
    };
    if print_stdin && print_args.iter().any(|a| a.contains("{prompt}")) {
        return Err("printArgs must not contain {prompt} with printStdin".into());
    }
    Ok(Harness {
        id: id.to_owned(),
        command,
        model_args: optional_list(obj, "modelArgs")?,
        prompt_args: optional_list(obj, "promptArgs")?,
        add_dir_args: optional_list(obj, "addDirArgs")?,
        models: optional_list(obj, "models")?,
        default_model,
        exit_input: typed("exitInput")?,
        interrupt_input: typed("interruptInput")?,
        resume_args: optional_list(obj, "resumeArgs")?,
        print_args,
        print_stdin,
        slash_skills: match obj.get("slashSkills") {
            None => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err("slashSkills must be a boolean".into()),
        },
        skills_dir: match obj.get("skillsDir") {
            None => None,
            Some(Value::String(d)) if !d.trim().is_empty() => Some(d.clone()),
            Some(_) => return Err("skillsDir must be a non-empty string".into()),
        },
        account_env: match obj.get("accountEnv") {
            None => None,
            Some(Value::String(v)) if is_env_name(v) => Some(v.clone()),
            Some(_) => return Err("accountEnv must be an environment variable name".into()),
        },
    })
}

/// Whether `name` is a portable environment variable name: `[A-Za-z_][A-Za-z0-9_]*`.
pub fn is_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Resolves the `harnesses` map. Invalid entries warn and are skipped; a valid entry with the id
/// of a default replaces it. Without a valid entry the defaults stay.
pub fn resolve(value: &Value, warnings: &mut Vec<String>) -> Vec<Harness> {
    let mut out = default_harnesses();
    let Some(map) = value.as_object() else {
        warnings.push("harnesses must be an object".into());
        return out;
    };
    for (id, entry) in map {
        match parse_one(id, entry) {
            Ok(h) => match out.iter_mut().find(|d| d.id == *id) {
                Some(slot) => *slot = h,
                None => out.push(h),
            },
            Err(e) => warnings.push(format!("harnesses.{id}: {e}; ignored")),
        }
    }
    out
}

/// The skill directory of `h` as a path: a leading `~` (alone or before a separator) is `home`.
/// `None` when the harness has none.
pub fn skills_dir_path(h: &Harness, home: &std::path::Path) -> Option<std::path::PathBuf> {
    let dir = h.skills_dir.as_deref()?;
    let rest = match dir.strip_prefix('~') {
        Some("") => return Some(home.to_path_buf()),
        Some(r) if r.starts_with('/') || r.starts_with('\\') => &r[1..],
        _ => return Some(std::path::PathBuf::from(dir)),
    };
    Some(home.join(rest))
}

fn expand(template: &[String], placeholder: &str, value: &str) -> Vec<String> {
    template
        .iter()
        .map(|t| t.replace(placeholder, value))
        .collect()
}

/// The directories an agent must reach besides its cwd: the worktrees of its multi-repo task
/// (ADR 0029). `Reach::default()` is a plain start (no task, nothing added).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reach {
    pub cwd: PathBuf,
    pub worktrees: Vec<PathBuf>,
}

impl Reach {
    /// The worktrees not under the cwd, in order, each once: those the cwd does not hold.
    pub fn outside(&self) -> Vec<&Path> {
        let cwd = normal(&self.cwd);
        let mut out: Vec<&Path> = Vec::new();
        for w in &self.worktrees {
            if !normal(w).starts_with(&cwd) && !out.iter().any(|o| normal(o) == normal(w)) {
                out.push(w);
            }
        }
        out
    }
}

/// `path` without `.` and with `..` applied, lexically (no file system access).
fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The `addDirArgs` of `h` for every worktree of `reach` outside its cwd.
fn add_dirs(h: &Harness, reach: &Reach) -> Vec<String> {
    reach
        .outside()
        .into_iter()
        .flat_map(|d| expand(&h.add_dir_args, "{dir}", &d.display().to_string()))
        .collect()
}

/// The argv to start `h`: the command, then the model arguments when a model is chosen (else the
/// default model, else none: the harness default), then the `addDirArgs` per worktree of `reach`
/// outside its cwd, then the prompt arguments when there is a prompt.
pub fn build_argv(
    h: &Harness,
    model: Option<&str>,
    prompt: Option<&str>,
    reach: &Reach,
) -> Vec<String> {
    let mut argv = h.command.clone();
    let model = model
        .filter(|m| !m.trim().is_empty())
        .or(h.default_model.as_deref());
    if let Some(m) = model {
        argv.extend(expand(&h.model_args, "{model}", m));
    }
    argv.extend(add_dirs(h, reach));
    if let Some(p) = prompt.filter(|p| !p.is_empty()) {
        argv.extend(expand(&h.prompt_args, "{prompt}", p));
    }
    argv
}

/// The argv to resume `session` in `h`: the command, then the resume arguments with `{session}`
/// replaced per element (a session with spaces stays one element), then the `addDirArgs` of
/// `reach` as for a start. `None` without `resumeArgs`.
pub fn build_resume_argv(h: &Harness, session: &str, reach: &Reach) -> Option<Vec<String>> {
    if h.resume_args.is_empty() {
        return None;
    }
    let mut argv = h.command.clone();
    argv.extend(expand(&h.resume_args, "{session}", session));
    argv.extend(add_dirs(h, reach));
    Some(argv)
}

/// A headless call of a harness: its argv and what is written to its stdin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintCall {
    /// The id of the harness, for messages.
    pub id: String,
    pub argv: Vec<String>,
    /// The prompt of a harness with `print_stdin`; `None`: the prompt is in `argv`.
    pub input: Option<String>,
}

/// The headless call of `h` with `prompt`: the command, then the print arguments. With
/// `print_stdin` the prompt is the input, else `{prompt}` is replaced per element. `None` when the
/// harness has neither.
pub fn build_print_call(h: &Harness, prompt: &str) -> Option<PrintCall> {
    let mut argv = h.command.clone();
    let input = if h.print_stdin {
        argv.extend(h.print_args.clone());
        Some(prompt.to_owned())
    } else {
        if !h.print_args.iter().any(|a| a.contains("{prompt}")) {
            return None;
        }
        argv.extend(expand(&h.print_args, "{prompt}", prompt));
        None
    };
    Some(PrintCall {
        id: h.id.clone(),
        argv,
        input,
    })
}

fn info_with(harnesses: Vec<Harness>, available: impl Fn(&str) -> bool) -> Vec<HarnessInfo> {
    harnesses
        .into_iter()
        .map(|harness| {
            let available = available(&harness.command[0]);
            HarnessInfo { harness, available }
        })
        .collect()
}

/// The harnesses with availability: the program resolves on the `PATH` of a child (on Windows
/// including `.cmd`/`.exe` shims through `PATHEXT`).
pub fn with_availability(harnesses: Vec<Harness>) -> Vec<HarnessInfo> {
    let path = gui_path::child_path();
    info_with(harnesses, |p| gui_path::resolve_program(p, &path).is_some())
}

#[cfg(test)]
#[path = "harness_tests.rs"]
mod tests;
