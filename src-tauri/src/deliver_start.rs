//! Start a deliver loop from the app (#746): the user's explicit action opens a tab named
//! `deliver <target>` in the space of the repository and types `deliver-loop …` into it. poimen
//! is only the launcher; the loop starts its agent sessions itself. The arguments are built here
//! from validated values (never concatenated from free text) and quoted for the shell of the
//! terminal with `poimen_client::agent::command_line`.

use std::collections::BTreeMap;

use poimen_client::agent::{ShellKind, command_line};
use serde::{Deserialize, Serialize};

use crate::backend::Backend;
use crate::trust::{self, Decision, Gate, Sources, TrustRequest};

/// The installed command (the shim of skills-manage).
pub const COMMAND: &str = "deliver-loop";

/// What the loop runs on.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Target {
    /// `M<nnn>`.
    Milestone { name: String },
    /// `12 15`.
    Issues { numbers: Vec<u64> },
}

/// The dialog's values, as the webview sends them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub target: Target,
    /// `--watch`: the loop waits for blockers and new ready issues until it is stopped.
    #[serde(default)]
    pub watch: bool,
}

/// The arguments of `deliver-loop` for `request`, or why a value is rejected.
pub fn args(request: &Request) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    match &request.target {
        Target::Milestone { name } => {
            let digits = name.strip_prefix('M').unwrap_or("");
            if digits.is_empty() || digits.len() > 6 || !digits.bytes().all(|b| b.is_ascii_digit())
            {
                return Err(format!("\"{name}\" is not a milestone name (M<nnn>)"));
            }
            out.push(name.clone());
        }
        Target::Issues { numbers } => {
            if numbers.is_empty() || numbers.contains(&0) {
                return Err("an issue number must be a positive number".into());
            }
            out.extend(numbers.iter().map(u64::to_string));
        }
    }
    if request.watch {
        out.push("--watch".to_owned());
    }
    Ok(out)
}

/// The name of the tab: `deliver M016` or `deliver #12,#15`.
pub fn tab_name(request: &Request) -> String {
    match &request.target {
        Target::Milestone { name } => format!("deliver {name}"),
        Target::Issues { numbers } => {
            let list: Vec<String> = numbers.iter().map(|n| format!("#{n}")).collect();
            format!("deliver {}", list.join(","))
        }
    }
}

/// The command line to type, quoted for a shell of `kind`.
pub fn line(request: &Request, kind: ShellKind) -> Result<String, String> {
    let args = args(request)?;
    command_line(COMMAND, &args, kind)
        .ok_or_else(|| "cmd.exe cannot take the command line; use PowerShell".to_owned())
}

/// The kind of the shell a new local terminal runs (`poimen-server`'s default shell).
fn local_shell() -> ShellKind {
    if cfg!(windows) {
        return ShellKind::PowerShell;
    }
    ShellKind::of(&std::env::var("SHELL").unwrap_or_default())
}

/// Whether `deliver-loop` is a file in a directory of `path`.
pub fn available_in(path: &str) -> bool {
    poimen_core::gui_path::resolve_program(COMMAND, path).is_some()
}

/// Refuses a start while the user turned Deliver off (`deliver.enabled: false`). Automatic is not
/// refused here: without the command `start` answers `Missing`.
fn check_enabled(enabled: Option<bool>) -> Result<(), String> {
    if enabled == Some(false) {
        return Err("Deliver is turned off (setting deliver.enabled)".into());
    }
    Ok(())
}

/// `deliver.base` of `<root>/.agents/config.json`: the base branch the loop will use, if set.
pub fn configured_base(root: &str) -> Option<String> {
    let text =
        std::fs::read_to_string(std::path::Path::new(root).join(".agents/config.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let base = json.get("deliver")?.get("base")?.as_str()?.trim();
    (!base.is_empty()).then(|| base.to_owned())
}

/// The base branch the loop uses in the repository at `root`: `deliver.base`, else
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
    /// `deliver-loop` is on the `PATH`.
    pub available: bool,
    /// The base branch the loop uses (`loop_base`); `None` when it cannot be told.
    pub base: Option<String>,
    /// The exact command line, empty while a value is rejected.
    pub command: String,
    /// The first rejected value, if any.
    pub error: Option<String>,
    pub tab: String,
}

/// The plan for `request` in the repository of `dir`. Read-only.
pub fn plan(dir: &str, request: &Request, path: &str, kind: ShellKind) -> Plan {
    let root = poimen_core::git::toplevel(dir).unwrap_or_else(|| dir.to_owned());
    let (command, error) = match line(request, kind) {
        Ok(command) => (command, None),
        Err(e) => (String::new(), Some(e)),
    };
    Plan {
        available: available_in(path),
        base: loop_base(&root),
        command,
        error,
        tab: tab_name(request),
    }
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
    /// `deliver-loop` is not installed; nothing was started.
    Missing,
}

/// Starts the loop in a new tab of the space `space_id`. The project file goes through
/// `trust::gate` first (the shim can run a project-local copy of the skill, which is project
/// code); `persist(hash)` stores a fresh trust. Nothing is started without the command on `path`.
#[allow(clippy::too_many_arguments)]
pub fn start(
    enabled: Option<bool>,
    backend: &dyn Backend,
    sources: &Sources,
    trusted: &BTreeMap<String, String>,
    decision: Option<&Decision>,
    persist: &dyn Fn(&str) -> Result<(), String>,
    path: &str,
    kind: ShellKind,
    space_id: &str,
    dir: &str,
    request: &Request,
) -> Result<Outcome, String> {
    check_enabled(enabled)?;
    let command = line(request, kind)?;
    if !available_in(path) {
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

/// Whether `deliver-loop` is found: what the automatic `deliver.enabled` follows.
#[tauri::command]
pub async fn deliver_available() -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(|| available_in(&poimen_core::gui_path::child_path()))
        .await
        .map_err(|e| e.to_string())
}

/// The plan of the dialog for the repository of `dir`.
#[tauri::command]
pub async fn deliver_plan(dir: String, request: Request) -> Result<Plan, String> {
    tauri::async_runtime::spawn_blocking(move || {
        plan(
            &dir,
            &request,
            &poimen_core::gui_path::child_path(),
            local_shell(),
        )
    })
    .await
    .map_err(|e| e.to_string())
}

/// Starts the loop in a new tab of the space `space_id` (a user action, from the dialog).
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
            &request,
        )
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend_fake::FakeBackend;
    use crate::test_dir::TestDir;

    fn milestone(name: &str) -> Request {
        Request {
            target: Target::Milestone { name: name.into() },
            watch: false,
        }
    }

    fn issues(numbers: &[u64]) -> Request {
        Request {
            target: Target::Issues {
                numbers: numbers.to_vec(),
            },
            ..milestone("M1")
        }
    }

    fn words(args: Vec<String>) -> Vec<String> {
        args
    }

    /// A directory with an executable named `deliver-loop`, as a `PATH`.
    fn path_with_loop() -> (TestDir, String) {
        let dir = TestDir::new("poimen-deliver-");
        let name = if cfg!(windows) {
            "deliver-loop.cmd"
        } else {
            COMMAND
        };
        std::fs::write(dir.join(name), "").unwrap();
        let path = dir.to_string_lossy().into_owned();
        (dir, path)
    }

    const NOTHING: &str = "";

    fn untrusted_sources() -> Sources {
        Sources {
            root: "/work/app".into(),
            project: Some((
                "/work/app/.poimen/config.json".into(),
                r#"{"setup": "pnpm install"}"#.into(),
            )),
            legacy: None,
            include: None,
        }
    }

    fn ok_persist(_: &str) -> Result<(), String> {
        Ok(())
    }

    #[test]
    fn a_milestone_target_is_one_argument() {
        assert_eq!(words(args(&milestone("M016")).unwrap()), ["M016"]);
    }

    #[test]
    fn issue_targets_are_one_argument_each() {
        assert_eq!(words(args(&issues(&[12, 15])).unwrap()), ["12", "15"]);
    }

    #[test]
    fn a_bad_milestone_is_rejected() {
        for name in [
            "",
            "M",
            "016",
            "m16",
            "M1 --max 9",
            "M1;ls",
            "M-1",
            "M1234567",
        ] {
            assert!(args(&milestone(name)).is_err(), "{name}");
        }
    }

    #[test]
    fn a_bad_issue_list_is_rejected() {
        assert!(args(&issues(&[])).is_err());
        assert!(args(&issues(&[12, 0])).is_err());
    }

    #[test]
    fn watch_follows_the_target() {
        let request = Request {
            watch: true,
            ..issues(&[12, 15])
        };
        assert_eq!(words(args(&request).unwrap()), ["12", "15", "--watch"]);
    }

    #[test]
    fn the_command_line_is_the_loop_and_its_arguments() {
        let request = Request {
            watch: true,
            ..milestone("M016")
        };
        for kind in [ShellKind::Posix, ShellKind::PowerShell] {
            assert_eq!(
                line(&request, kind).unwrap(),
                "deliver-loop M016 --watch",
                "{kind:?}"
            );
        }
        assert!(line(&request, ShellKind::Cmd).is_err());
    }

    #[test]
    fn a_request_without_watch_parses_as_off() {
        let request: Request =
            serde_json::from_str(r#"{"target": {"kind": "milestone", "name": "M2"}}"#).unwrap();
        assert!(!request.watch);
    }

    #[test]
    fn the_tab_is_named_after_the_target() {
        assert_eq!(tab_name(&milestone("M016")), "deliver M016");
        assert_eq!(tab_name(&issues(&[12, 15])), "deliver #12,#15");
    }

    #[test]
    fn the_command_is_found_only_on_the_path() {
        assert!(available_in(&path_with_loop().1));
        assert!(!available_in(NOTHING));
        let dir = TestDir::new("poimen-deliver-");
        assert!(!available_in(dir.join("nothing-here").to_str().unwrap()));
    }

    #[test]
    fn the_base_is_read_from_the_agents_config() {
        let dir = TestDir::new("poimen-deliver-base-");
        std::fs::create_dir_all(dir.join(".agents")).unwrap();
        let root = dir.to_string_lossy().into_owned();
        assert_eq!(configured_base(&root), None);
        std::fs::write(
            dir.join(".agents/config.json"),
            r#"{"deliver": {"base": "release/next"}}"#,
        )
        .unwrap();
        assert_eq!(configured_base(&root).as_deref(), Some("release/next"));
        std::fs::write(dir.join(".agents/config.json"), r#"{"deliver": {}}"#).unwrap();
        assert_eq!(configured_base(&root), None);
    }

    /// A repository whose `origin` has `main` as its default branch, and `release/next` if asked.
    fn repo(release_next: bool) -> TestDir {
        let dir = TestDir::new("poimen-deliver-repo-");
        let git = |args: &[&str]| {
            let out = crate::gui_path::command("git")
                .arg("-C")
                .arg(&*dir)
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}");
        };
        git(&["init", "-q", "-b", "work"]);
        git(&["config", "user.name", "t"]);
        git(&["config", "user.email", "t@example.com"]);
        git(&["config", "commit.gpgsign", "false"]);
        git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        git(&[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ]);
        if release_next {
            git(&["update-ref", "refs/remotes/origin/release/next", "HEAD"]);
        }
        dir
    }

    #[test]
    fn the_base_is_deliver_base_else_release_next_else_the_default_branch() {
        let plain = repo(false);
        let root = plain.to_string_lossy().into_owned();
        assert_eq!(loop_base(&root).as_deref(), Some("main"));
        let next = repo(true);
        let root = next.to_string_lossy().into_owned();
        assert_eq!(loop_base(&root).as_deref(), Some("release/next"));
        std::fs::create_dir_all(next.join(".agents")).unwrap();
        std::fs::write(
            next.join(".agents/config.json"),
            r#"{"deliver": {"base": "develop"}}"#,
        )
        .unwrap();
        assert_eq!(loop_base(&root).as_deref(), Some("develop"));
        let shown = plan(&root, &milestone("M2"), NOTHING, ShellKind::Posix);
        assert_eq!(shown.base.as_deref(), Some("develop"));
    }

    #[test]
    fn a_start_opens_a_named_tab_and_types_the_command() {
        let fake = FakeBackend::default();
        let outcome = start(
            None,
            &fake,
            &Sources::default(),
            &BTreeMap::new(),
            None,
            &ok_persist,
            &path_with_loop().1,
            ShellKind::Posix,
            "w1",
            "/work/app",
            &milestone("M016"),
        )
        .unwrap();
        assert!(matches!(outcome, Outcome::Started { .. }), "{outcome:?}");
        let calls = fake.calls();
        assert!(
            calls[0].starts_with("create_terminal w1 /work/app"),
            "{calls:?}"
        );
        assert!(calls[1].contains("deliver M016"), "{calls:?}");
        assert!(calls[2].contains("deliver-loop M016"), "{calls:?}");
    }

    #[test]
    fn turned_off_refuses_and_starts_nothing_on_and_automatic_start() {
        let run = |enabled| {
            let fake = FakeBackend::default();
            let outcome = start(
                enabled,
                &fake,
                &Sources::default(),
                &BTreeMap::new(),
                None,
                &ok_persist,
                &path_with_loop().1,
                ShellKind::Posix,
                "w1",
                "/work/app",
                &milestone("M016"),
            );
            (outcome, fake.calls().len())
        };
        let (off, calls) = run(Some(false));
        assert!(off.unwrap_err().contains("turned off"));
        assert_eq!(calls, 0);
        for enabled in [Some(true), None] {
            let (outcome, _) = run(enabled);
            assert!(
                matches!(outcome, Ok(Outcome::Started { .. })),
                "{enabled:?}"
            );
        }
    }

    #[test]
    fn without_the_command_nothing_starts() {
        let fake = FakeBackend::default();
        let outcome = start(
            None,
            &fake,
            &Sources::default(),
            &BTreeMap::new(),
            None,
            &ok_persist,
            NOTHING,
            ShellKind::Posix,
            "w1",
            "/work/app",
            &milestone("M016"),
        )
        .unwrap();
        assert_eq!(outcome, Outcome::Missing);
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn an_untrusted_project_asks_and_starts_nothing() {
        let fake = FakeBackend::default();
        let outcome = start(
            None,
            &fake,
            &untrusted_sources(),
            &BTreeMap::new(),
            None,
            &ok_persist,
            &path_with_loop().1,
            ShellKind::Posix,
            "w1",
            "/work/app",
            &milestone("M016"),
        )
        .unwrap();
        assert!(matches!(outcome, Outcome::Ask { .. }), "{outcome:?}");
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn a_trust_answer_stores_the_hash_and_starts() {
        let fake = FakeBackend::default();
        let sources = untrusted_sources();
        let stored = std::sync::Mutex::new(Vec::new());
        let persist = |hash: &str| -> Result<(), String> {
            stored.lock().unwrap().push(hash.to_owned());
            Ok(())
        };
        let decision = Decision::Trust {
            hash: sources.hash().unwrap(),
        };
        let outcome = start(
            None,
            &fake,
            &sources,
            &BTreeMap::new(),
            Some(&decision),
            &persist,
            &path_with_loop().1,
            ShellKind::Posix,
            "w1",
            "/work/app",
            &milestone("M016"),
        )
        .unwrap();
        assert!(matches!(outcome, Outcome::Started { .. }), "{outcome:?}");
        assert_eq!(stored.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_declined_trust_starts_nothing() {
        let fake = FakeBackend::default();
        let outcome = start(
            None,
            &fake,
            &untrusted_sources(),
            &BTreeMap::new(),
            Some(&Decision::Without),
            &ok_persist,
            &path_with_loop().1,
            ShellKind::Posix,
            "w1",
            "/work/app",
            &milestone("M016"),
        )
        .unwrap();
        assert_eq!(outcome, Outcome::Declined);
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn a_failing_backend_step_is_an_error() {
        let fake = FakeBackend::default();
        fake.fail_on("create_terminal");
        let result = start(
            None,
            &fake,
            &Sources::default(),
            &BTreeMap::new(),
            None,
            &ok_persist,
            &path_with_loop().1,
            ShellKind::Posix,
            "w1",
            "/work/app",
            &milestone("M016"),
        );
        assert_eq!(result, Err("boom".into()));
    }

    #[test]
    fn the_plan_shows_the_command_and_the_missing_command() {
        let plan = plan(
            "/nonexistent-dir",
            &milestone("M2"),
            NOTHING,
            ShellKind::Posix,
        );
        assert!(!plan.available);
        assert_eq!(plan.base, None);
        assert_eq!(plan.command, "deliver-loop M2");
        let bad = super::plan(
            "/nonexistent-dir",
            &milestone("x"),
            NOTHING,
            ShellKind::Posix,
        );
        assert!(bad.command.is_empty() && bad.error.is_some());
    }
}
