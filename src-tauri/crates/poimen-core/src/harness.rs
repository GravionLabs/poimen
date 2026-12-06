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
    /// Appended to `command` to resume a session; `{session}` is replaced inside an element.
    /// Empty: the harness cannot resume.
    pub resume_args: Vec<String>,
    /// Appended to `command` for a headless one-shot call that prints its answer and exits;
    /// `{prompt}` is replaced inside an element. Empty: the harness cannot be called headless.
    pub print_args: Vec<String>,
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
            resume_args: strings(&["--resume", "{session}"]),
            print_args: strings(&["-p", "{prompt}"]),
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
            resume_args: strings(&["--resume", "{session}"]),
            print_args: strings(&["-p", "{prompt}"]),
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
            resume_args: strings(&["--session", "{session}"]),
            // After `--` a prompt that starts with `-` is not read as an option.
            print_args: strings(&["run", "--", "{prompt}"]),
            slash_skills: false,
            // opencode reads global skills from `~/.config/opencode/skills/<name>/SKILL.md`.
            skills_dir: Some("~/.config/opencode/skills".into()),
            account_env: None,
        },
        // Codex CLI (#1380): the prompt is the positional argument, `exec` is its one-shot mode.
        // No resume (its `resume` is a subcommand and the hook reports `done` only) and no
        // skill folder poimen knows.
        Harness {
            id: "codex".into(),
            command: strings(&["codex"]),
            model_args: strings(&["--model", "{model}"]),
            prompt_args: strings(&["{prompt}"]),
            add_dir_args: Vec::new(),
            models: Vec::new(),
            default_model: None,
            exit_input: Some("/exit".into()),
            resume_args: Vec::new(),
            print_args: strings(&["exec", "--", "{prompt}"]),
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
    let exit_input = match obj.get("exitInput") {
        None => None,
        Some(Value::String(m)) if !m.trim().is_empty() => Some(m.clone()),
        Some(_) => return Err("exitInput must be a non-empty string".into()),
    };
    Ok(Harness {
        id: id.to_owned(),
        command,
        model_args: optional_list(obj, "modelArgs")?,
        prompt_args: optional_list(obj, "promptArgs")?,
        add_dir_args: optional_list(obj, "addDirArgs")?,
        models: optional_list(obj, "models")?,
        default_model,
        exit_input,
        resume_args: optional_list(obj, "resumeArgs")?,
        print_args: optional_list(obj, "printArgs")?,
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

/// The argv for a headless call of `h` with `prompt`: the command, then the print arguments with
/// `{prompt}` replaced per element. `None` without `printArgs` or without a `{prompt}` in them.
pub fn build_print_argv(h: &Harness, prompt: &str) -> Option<Vec<String>> {
    if !h.print_args.iter().any(|a| a.contains("{prompt}")) {
        return None;
    }
    let mut argv = h.command.clone();
    argv.extend(expand(&h.print_args, "{prompt}", prompt));
    Some(argv)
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
mod tests {
    use super::*;
    use serde_json::json;

    fn plain_argv(h: &Harness, model: Option<&str>, prompt: Option<&str>) -> Vec<String> {
        build_argv(h, model, prompt, &Reach::default())
    }

    fn plain_resume(h: &Harness, session: &str) -> Option<Vec<String>> {
        build_resume_argv(h, session, &Reach::default())
    }

    fn task_reach(cwd: &str) -> Reach {
        Reach {
            cwd: cwd.into(),
            worktrees: vec!["/t/task/api".into(), "/t/task/app".into()],
        }
    }

    #[test]
    fn a_worktree_under_the_cwd_adds_no_directory() {
        // The task folder is the cwd (ADR 0029): every worktree is in reach already.
        for h in default_harnesses() {
            assert_eq!(
                build_argv(&h, None, Some("go"), &task_reach("/t/task")),
                plain_argv(&h, None, Some("go")),
                "{}",
                h.id
            );
        }
        let r = Reach {
            cwd: "/t/task/./".into(),
            worktrees: vec!["/t/task/api/../app".into()],
        };
        assert!(r.outside().is_empty());
    }

    #[test]
    fn claude_and_copilot_add_each_worktree_outside_the_cwd_before_the_prompt() {
        let d = default_harnesses();
        let reach = task_reach("/t/task/api");
        assert_eq!(
            build_argv(&d[0], Some("opus"), Some("a b"), &reach),
            ["claude", "--model", "opus", "--add-dir=/t/task/app", "a b"]
        );
        assert_eq!(
            build_argv(&d[1], None, Some("a b"), &reach),
            ["copilot", "--add-dir=/t/task/app", "-i", "a b"]
        );
        let elsewhere = task_reach("/home/u");
        assert_eq!(
            build_argv(&d[0], None, None, &elsewhere),
            ["claude", "--add-dir=/t/task/api", "--add-dir=/t/task/app"]
        );
        assert_eq!(
            build_resume_argv(&d[0], "s1", &reach).unwrap(),
            ["claude", "--resume", "s1", "--add-dir=/t/task/app"]
        );
    }

    #[test]
    fn opencode_cannot_add_a_directory() {
        let h = &default_harnesses()[2];
        assert!(h.add_dir_args.is_empty());
        assert_eq!(
            build_argv(h, None, Some("go"), &task_reach("/t/task/api")),
            ["opencode", "--prompt", "go"]
        );
    }

    #[test]
    fn a_config_entry_sets_add_dir_args_and_a_spaced_dir_stays_one_element() {
        let (h, w) = resolved(json!({
            "other": {"command": ["other"], "addDirArgs": ["--dir", "{dir}"]},
            "bad": {"command": ["bad"], "addDirArgs": "x"}
        }));
        assert_eq!(w.len(), 1);
        let reach = Reach {
            cwd: "/w".into(),
            worktrees: vec!["/t/my task/a; $(x)".into(), "/t/my task/a; $(x)".into()],
        };
        assert_eq!(
            build_argv(&h[4], None, None, &reach),
            ["other", "--dir", "/t/my task/a; $(x)"]
        );
        assert_eq!(
            serde_json::to_value(&h[4]).unwrap()["addDirArgs"],
            json!(["--dir", "{dir}"])
        );
    }

    fn resolved(v: Value) -> (Vec<Harness>, Vec<String>) {
        let mut w = Vec::new();
        let h = resolve(&v, &mut w);
        (h, w)
    }

    #[test]
    fn defaults_are_claude_copilot_and_opencode() {
        let d = default_harnesses();
        assert_eq!(d[0].id, "claude");
        assert_eq!(d[0].command, ["claude"]);
        assert_eq!(d[0].model_args, ["--model", "{model}"]);
        assert_eq!(d[0].prompt_args, ["{prompt}"]);
        assert_eq!(d[0].models, ["opus", "sonnet", "haiku"]);
        assert_eq!(d[1].id, "copilot");
        assert_eq!(d[1].prompt_args, ["-i", "{prompt}"]);
        assert_eq!(d.len(), 4);
        assert_eq!(d[2].id, "opencode");
        assert_eq!(d[2].command, ["opencode"]);
        assert_eq!(d[2].model_args, ["--model", "{model}"]);
        assert_eq!(d[2].prompt_args, ["--prompt", "{prompt}"]);
        assert!(d[2].models.is_empty());
    }

    #[test]
    fn opencode_builds_its_argv() {
        let h = &default_harnesses()[2];
        assert_eq!(plain_argv(h, None, None), ["opencode"]);
        assert_eq!(
            plain_argv(h, Some("anthropic/opus"), Some("a b; $(x)")),
            [
                "opencode",
                "--model",
                "anthropic/opus",
                "--prompt",
                "a b; $(x)"
            ]
        );
        assert_eq!(
            plain_resume(h, "ses_1").unwrap(),
            ["opencode", "--session", "ses_1"]
        );
        assert_eq!(
            build_print_argv(h, "-x y").unwrap(),
            ["opencode", "run", "--", "-x y"]
        );
    }

    #[test]
    fn defaults_end_and_resume_a_session() {
        for h in default_harnesses().into_iter().take(2) {
            assert_eq!(h.exit_input.as_deref(), Some("/exit"), "{}", h.id);
            assert_eq!(h.resume_args, ["--resume", "{session}"], "{}", h.id);
        }
    }

    #[test]
    fn defaults_print_headless_and_a_config_entry_can_drop_it() {
        for h in default_harnesses().into_iter().take(2) {
            assert_eq!(h.print_args, ["-p", "{prompt}"], "{}", h.id);
        }
        let (h, w) = resolved(json!({
            "claude": {"command": ["claude"]},
            "other": {"command": ["other"], "printArgs": ["--print", "{prompt}"]},
            "bad": {"command": ["bad"], "printArgs": "x"}
        }));
        assert_eq!(w.len(), 1);
        assert!(h[0].print_args.is_empty());
        assert_eq!(h[4].print_args, ["--print", "{prompt}"]);
        assert_eq!(
            serde_json::to_value(&h[4]).unwrap()["printArgs"][0],
            "--print"
        );
    }

    #[test]
    fn defaults_take_slash_skills_and_a_config_entry_sets_it() {
        for h in default_harnesses() {
            assert_eq!(
                h.slash_skills,
                h.id == "claude" || h.id == "copilot",
                "{}",
                h.id
            );
        }
        let (h, w) = resolved(json!({
            "claude": {"command": ["claude"]},
            "other": {"command": ["other"], "slashSkills": true},
            "plain": {"command": ["plain"]},
            "bad": {"command": ["bad"], "slashSkills": "yes"}
        }));
        assert_eq!(w.len(), 1);
        assert!(!h[0].slash_skills, "an entry replaces the default");
        let by_id = |id: &str| h.iter().find(|x| x.id == id).unwrap();
        assert!(by_id("other").slash_skills);
        assert!(!by_id("plain").slash_skills);
        assert_eq!(
            serde_json::to_value(by_id("other")).unwrap()["slashSkills"],
            true
        );
    }

    #[test]
    fn defaults_name_the_skill_directory_of_each_agent() {
        let home = std::path::Path::new("/home/u");
        let dirs: Vec<_> = default_harnesses()
            .iter()
            .filter_map(|h| skills_dir_path(h, home))
            .collect();
        assert_eq!(
            dirs,
            [
                home.join(".claude/skills"),
                home.join(".copilot/skills"),
                home.join(".config/opencode/skills"),
            ]
        );
        assert_eq!(
            serde_json::to_value(&default_harnesses()[0]).unwrap()["skillsDir"],
            "~/.claude/skills"
        );
    }

    #[test]
    fn a_config_entry_sets_or_drops_the_skill_directory() {
        let (h, w) = resolved(json!({
            "claude": {"command": ["claude"]},
            "other": {"command": ["other"], "skillsDir": "/opt/skills"},
            "tilde": {"command": ["t"], "skillsDir": "~"},
            "bad": {"command": ["bad"], "skillsDir": ""}
        }));
        assert_eq!(w.len(), 1);
        let home = std::path::Path::new("/home/u");
        let by_id = |id: &str| h.iter().find(|x| x.id == id).unwrap();
        assert_eq!(skills_dir_path(by_id("claude"), home), None);
        assert_eq!(
            skills_dir_path(by_id("other"), home),
            Some("/opt/skills".into())
        );
        assert_eq!(skills_dir_path(by_id("tilde"), home), Some(home.into()));
    }

    #[test]
    fn claude_takes_an_account_through_its_config_dir_and_the_argv_stays() {
        let d = default_harnesses();
        let dir = std::path::Path::new("/home/u/.claude work");
        let env = crate::accounts::env_of(&d[0], dir).unwrap();
        assert_eq!(env.len(), 1);
        assert_eq!(env["CLAUDE_CONFIG_DIR"], "/home/u/.claude work");
        // The account is only the environment: the argv of a start and a resume is the same.
        assert_eq!(plain_argv(&d[0], None, Some("go")), ["claude", "go"]);
        assert_eq!(
            plain_resume(&d[0], "s1").unwrap(),
            ["claude", "--resume", "s1"]
        );
        assert_eq!(crate::accounts::env_of(&d[1], dir), None);
        assert_eq!(crate::accounts::env_of(&d[2], dir), None);
        assert_eq!(
            serde_json::to_value(&d[0]).unwrap()["accountEnv"],
            "CLAUDE_CONFIG_DIR"
        );
    }

    #[test]
    fn a_config_entry_sets_or_refuses_an_account_env() {
        let (h, w) = resolved(json!({
            "claude": {"command": ["claude"]},
            "other": {"command": ["other"], "accountEnv": "CODEX_HOME"},
            "bad": {"command": ["bad"], "accountEnv": "X=1; rm"}
        }));
        assert_eq!(w.len(), 1);
        let by_id = |id: &str| h.iter().find(|x| x.id == id).unwrap();
        assert_eq!(
            by_id("claude").account_env,
            None,
            "an entry replaces the default"
        );
        assert_eq!(by_id("other").account_env.as_deref(), Some("CODEX_HOME"));
        assert!(is_env_name("_A1") && !is_env_name("1A") && !is_env_name(""));
    }

    #[test]
    fn print_argv_keeps_the_prompt_one_element() {
        let mut h = default_harnesses().remove(0);
        let argv = build_print_argv(&h, "a b; $(x)\nc").unwrap();
        assert_eq!(argv, ["claude", "-p", "a b; $(x)\nc"]);
        h.print_args.clear();
        assert_eq!(build_print_argv(&h, "x"), None);
        h.print_args = vec!["-p".into()];
        assert_eq!(build_print_argv(&h, "x"), None);
    }

    #[test]
    fn parses_exit_input_and_resume_args() {
        let (h, w) = resolved(json!({
            "claude": {"command": ["claude"], "exitInput": "/quit", "resumeArgs": ["-r", "{session}"]},
            "other": {"command": ["other"]}
        }));
        assert!(w.is_empty());
        assert_eq!(h[0].exit_input.as_deref(), Some("/quit"));
        assert_eq!(h[0].resume_args, ["-r", "{session}"]);
        assert_eq!(h[4].exit_input, None);
        assert!(h[4].resume_args.is_empty());
        let wire = serde_json::to_value(&h[0]).unwrap();
        assert_eq!(wire["exitInput"], "/quit");
        assert_eq!(wire["resumeArgs"], json!(["-r", "{session}"]));
    }

    #[test]
    fn invalid_exit_input_and_resume_args_warn() {
        let (h, w) = resolved(json!({
            "a": {"command": ["a"], "exitInput": ""},
            "b": {"command": ["b"], "resumeArgs": "x"}
        }));
        assert_eq!(h.len(), 4);
        assert_eq!(w.len(), 2);
    }

    #[test]
    fn resume_argv_expands_per_element() {
        let h = &default_harnesses()[0];
        assert_eq!(
            plain_resume(h, "abc-123").unwrap(),
            ["claude", "--resume", "abc-123"]
        );
        let spaced = "my session; $(id) \"q\"";
        assert_eq!(
            plain_resume(&default_harnesses()[1], spaced).unwrap(),
            ["copilot", "--resume", spaced]
        );
        let mut h = h.clone();
        h.resume_args = vec!["--resume={session}".into()];
        assert_eq!(plain_resume(&h, "a b").unwrap(), ["claude", "--resume=a b"]);
    }

    #[test]
    fn a_harness_without_resume_args_has_no_resume_argv() {
        let (h, _) = resolved(json!({"other": {"command": ["other"]}}));
        assert_eq!(plain_resume(&h[4], "s"), None);
    }

    #[test]
    fn parses_an_entry_and_overrides_a_default() {
        let (h, w) = resolved(json!({
            "claude": {"command": ["claude", "--x"], "modelArgs": ["-m", "{model}"],
                       "promptArgs": ["{prompt}"], "models": ["a"], "defaultModel": "a"},
            "other": {"command": ["other"]}
        }));
        assert!(w.is_empty());
        assert_eq!(h.len(), 5);
        assert_eq!(h[0].command, ["claude", "--x"]);
        assert_eq!(h[0].default_model.as_deref(), Some("a"));
        assert_eq!(h[4].id, "other");
        assert!(h[4].models.is_empty());
    }

    #[test]
    fn invalid_entries_warn_and_keep_defaults() {
        let (h, w) = resolved(json!({
            "claude": {"command": "claude"},
            "a": {"command": []},
            "b": {"command": ["b"], "models": [1]},
            "c": {"command": ["c"], "defaultModel": ""},
            "d": 5
        }));
        assert_eq!(h, default_harnesses());
        assert_eq!(w.len(), 5);
        assert!(w.contains(
            &"harnesses.a: command must be a non-empty array of strings; ignored".to_owned()
        ));
        let (h, w) = resolved(json!([]));
        assert_eq!(h, default_harnesses());
        assert_eq!(w, ["harnesses must be an object"]);
    }

    #[test]
    fn no_model_means_no_model_args() {
        let h = &default_harnesses()[0];
        assert_eq!(plain_argv(h, None, None), ["claude"]);
        assert_eq!(plain_argv(h, Some(" "), Some("go")), ["claude", "go"]);
        assert_eq!(
            plain_argv(h, Some("opus"), Some("go")),
            ["claude", "--model", "opus", "go"]
        );
    }

    #[test]
    fn default_model_applies_when_none_is_chosen() {
        let mut h = default_harnesses()[0].clone();
        h.default_model = Some("sonnet".into());
        assert_eq!(plain_argv(&h, None, None), ["claude", "--model", "sonnet"]);
        assert_eq!(
            plain_argv(&h, Some("haiku"), None),
            ["claude", "--model", "haiku"]
        );
    }

    #[test]
    fn a_hostile_prompt_stays_one_argv_element() {
        let h = &default_harnesses()[1];
        let prompt = "fix it; rm -rf / \"$(whoami)\" `id`\nline two 'q'";
        let argv = plain_argv(h, Some("auto"), Some(prompt));
        assert_eq!(argv, ["copilot", "--model", "auto", "-i", prompt]);
    }

    #[test]
    fn placeholders_expand_inside_an_element() {
        let mut h = default_harnesses()[0].clone();
        h.model_args = vec!["--model={model}".into()];
        assert_eq!(
            plain_argv(&h, Some("opus"), None),
            ["claude", "--model=opus"]
        );
    }

    #[test]
    fn a_windows_npm_shim_makes_a_harness_available() {
        let exists = |p: &std::path::Path| p == std::path::Path::new("/npm").join("copilot.cmd");
        let found = |p: &str, windows: bool| {
            gui_path::resolve_program_with(p, "/npm", windows, Some(".EXE;.CMD"), exists).is_some()
        };
        assert!(found("copilot", true));
        assert!(!found("copilot", false));
        assert!(!found("claude", true));
        assert!(!found("opencode", true));
    }

    #[test]
    fn availability_follows_the_lookup() {
        let info = info_with(default_harnesses(), |p| p == "opencode");
        assert!(!info[0].available);
        assert!(!info[1].available);
        assert!(info[2].available);
        let info = info_with(default_harnesses(), |p| p == "claude");
        assert!(info[0].available);
        assert!(!info[1].available);
        assert!(!info[2].available);
        let wire = serde_json::to_value(&info[0]).unwrap();
        assert_eq!(wire["id"], "claude");
        assert_eq!(wire["available"], true);
        assert_eq!(wire["modelArgs"], json!(["--model", "{model}"]));
    }
}
