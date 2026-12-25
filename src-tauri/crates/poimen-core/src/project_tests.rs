use super::*;
use crate::project_verify::VerifyPolicy;
use crate::test_dir::TestDir;

const FILE: &str = "/work/app/.poimen/config.json";

const FULL: &str = r#"{
        "layout": {"panes": [{"name": "agent", "command": "claude"},
                             {"name": "sh", "split": {"direction": "down"}}]},
        "setup": "pnpm install",
        "teardown": {"default": "echo bye", "windows": "echo bye-win"},
        "commands": [
            {"name": "test", "command": "pnpm test", "target": "terminal"},
            {"name": "review", "command": "/review", "target": "agent"}
        ],
        "presets": [{"name": "duo", "panes": [{"name": "a"}, {"name": "b", "split": {"direction": "right"}}]}]
    }"#;

#[test]
fn parses_every_key() {
    let l = parse(FILE, FULL, "macos");
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    let c = l.config;
    assert_eq!(c.layout.unwrap().panes.len(), 2);
    assert_eq!(c.setup.as_deref(), Some("pnpm install"));
    assert_eq!(c.teardown.as_deref(), Some("echo bye"));
    assert_eq!(c.commands.len(), 2);
    assert_eq!(c.commands[0].name, "test");
    assert_eq!(c.commands[0].target, Target::Terminal);
    assert_eq!(c.commands[1].target, Target::Agent);
    assert_eq!(c.presets[0].name, "duo");
    assert_eq!(c.presets[0].layout.panes.len(), 2);
}

#[test]
fn runners_of_a_repository_are_ignored_with_a_warning() {
    let l = parse(FILE, r#"{"runners": [{"name": "x"}]}"#, "macos");
    let why = "runners: ignored; runners are read from your user config only";
    assert_eq!(l.warnings, [format!("{FILE}: {why}")]);
}

#[test]
fn picks_the_command_by_platform_with_default_fallback() {
    let l = parse(FILE, FULL, "windows");
    assert_eq!(l.config.teardown.as_deref(), Some("echo bye-win"));
    let text = r#"{"commands":[{"name":"x","target":"terminal",
            "command":{"default":"d","linux":"l","macos":"m"}}]}"#;
    for (platform, want) in [("linux", "l"), ("macos", "m"), ("windows", "d")] {
        let l = parse(FILE, text, platform);
        assert_eq!(l.config.commands[0].command, want, "{platform}");
    }
}

#[test]
fn a_command_missing_for_the_platform_is_skipped_with_a_warning() {
    let text = r#"{"setup":{"linux":"make"},
            "commands":[{"name":"x","target":"agent","command":{"linux":"l"}},
                        {"name":"y","target":"agent","command":"ok"}]}"#;
    let l = parse(FILE, text, "macos");
    assert_eq!(l.config.setup, None);
    assert_eq!(l.config.commands.len(), 1);
    assert_eq!(l.config.commands[0].name, "y");
    assert_eq!(l.warnings.len(), 2);
    assert!(l.warnings[0].starts_with(&format!("{FILE}: setup")));
    assert!(l.warnings[1].contains("commands[0]") && l.warnings[1].contains("macos"));
}

#[test]
fn invalid_entries_are_dropped_and_the_rest_loads() {
    let text = r#"{
            "layout": {"panes": []},
            "setup": 3,
            "teardown": "ok",
            "commands": [
                {"command": "x", "target": "agent"},
                {"name": "a", "command": "x", "target": "agent"},
                {"name": "a", "command": "y", "target": "agent"},
                {"name": "b", "command": "x", "target": "other"},
                {"name": "c", "command": 5, "target": "terminal"},
                {"name": "d", "command": "x", "target": "terminal"}
            ],
            "presets": [{"name": "p", "panes": []}, {"panes": [{"name": "a"}]},
                        {"name": "q", "panes": [{"name": "a"}]},
                        {"name": "q", "panes": [{"name": "a"}]}]
        }"#;
    let l = parse(FILE, text, "linux");
    assert_eq!(l.config.layout, None);
    assert_eq!(l.config.setup, None);
    assert_eq!(l.config.teardown.as_deref(), Some("ok"));
    let names: Vec<_> = l.config.commands.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["a", "d"]);
    let presets: Vec<_> = l.config.presets.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(presets, ["q"]);
    assert_eq!(l.warnings.len(), 9, "{:#?}", l.warnings);
    assert!(l.warnings.iter().all(|w| w.starts_with(FILE)));
    assert!(l.warnings.iter().any(|w| w.contains("presets[0]")));
}

#[test]
fn invalid_json_is_one_warning_and_an_empty_config() {
    let l = parse(FILE, "{nope", "linux");
    assert_eq!(l.config, ProjectConfig::default());
    assert_eq!(l.warnings.len(), 1);
    assert!(l.warnings[0].contains(FILE));
}

#[test]
fn load_reads_the_file_and_a_missing_file_is_empty() {
    let dir = TestDir::new("poimen-project-");
    let root = dir.to_string_lossy().into_owned();
    assert_eq!(load(&root), Loaded::default());
    std::fs::create_dir_all(dir.join(".poimen")).unwrap();
    std::fs::write(dir.join(PROJECT_FILE), r#"{"setup":"make"}"#).unwrap();
    assert_eq!(load(&root).config.setup.as_deref(), Some("make"));
}

#[test]
fn shell_argv_per_platform() {
    let a = |p, sh, pwsh| shell_argv(p, sh, pwsh, "make down");
    assert_eq!(
        a("linux", Some("/usr/bin/zsh"), false),
        ["/usr/bin/zsh", "-lc", "make down"]
    );
    assert_eq!(a("macos", None, false), ["/bin/sh", "-lc", "make down"]);
    assert_eq!(
        a("windows", None, true),
        ["pwsh", "-NoProfile", "-Command", "make down"]
    );
    assert_eq!(
        a("windows", None, false),
        ["powershell.exe", "-NoProfile", "-Command", "make down"]
    );
}

#[test]
fn cleanup_argv_per_platform() {
    let line = Cmd::Shell("make clean".into());
    let a = |p, pwsh| cleanup_argv(p, pwsh, &line);
    assert_eq!(
        a("windows", true),
        ["pwsh", "-NoProfile", "-Command", "make clean"]
    );
    assert_eq!(
        a("windows", false),
        ["powershell.exe", "-NoProfile", "-Command", "make clean"]
    );
    assert_eq!(a("linux", true), ["sh", "-c", "make clean"]);
    assert_eq!(a("macos", false), ["sh", "-c", "make clean"]);
    let argv = Cmd::Argv(vec!["make".into(), "a b".into()]);
    assert_eq!(cleanup_argv("windows", true, &argv), ["make", "a b"]);
}

#[test]
fn teardown_of_picks_the_platform_command() {
    let text = r#"{"teardown": {"default": "d", "macos": "m", "linux": "l", "windows": "w"}}"#;
    let expected = match platform() {
        "macos" => "m",
        "windows" => "w",
        _ => "l",
    };
    assert_eq!(teardown_of(Some(("f", text))).as_deref(), Some(expected));
    assert_eq!(teardown_of(Some(("f", "{}"))), None);
    assert_eq!(teardown_of(None), None);
}

#[test]
fn failure_text_names_the_cause_and_keeps_the_output() {
    let r = |exit_code, timed_out, output: &str| RunResult {
        exit_code,
        timed_out,
        output: output.into(),
        truncated: false,
    };
    assert!(r(Some(0), false, "").success());
    assert_eq!(
        r(Some(2), false, "boom\n").failure_text(),
        "the teardown command failed (exit 2)\nboom"
    );
    assert_eq!(
        r(None, true, "").failure_text(),
        "the teardown command timed out"
    );
    assert!(!r(None, true, "").success());
}

#[test]
fn teardown_plan_follows_the_trust_gate() {
    use crate::trust::{Sources, sha256_hex};
    let text = r#"{"teardown": "make down"}"#;
    let sources = Sources {
        root: "/r".into(),
        project: Some(("/r/.poimen/config.json".into(), text.into())),
        legacy: None,
        include: None,
    };
    let none = std::collections::BTreeMap::new();
    let trusted = std::collections::BTreeMap::from([("/r".to_owned(), sha256_hex(text))]);
    let stale = std::collections::BTreeMap::from([("/r".to_owned(), sha256_hex("{}"))]);
    assert_eq!(teardown_plan(&sources, &none), TeardownPlan::Untrusted);
    assert_eq!(teardown_plan(&sources, &stale), TeardownPlan::Untrusted);
    assert_eq!(
        teardown_plan(&sources, &trusted),
        TeardownPlan::Run("make down".into())
    );
    let empty = Sources {
        root: "/r".into(),
        ..Default::default()
    };
    assert_eq!(teardown_plan(&empty, &none), TeardownPlan::None);
}

struct Fake(std::cell::RefCell<Vec<(Vec<String>, std::path::PathBuf)>>);
impl ProcessRunner for Fake {
    fn run(
        &self,
        argv: &[String],
        cwd: &Path,
        _env: &std::collections::BTreeMap<String, String>,
        t: Duration,
        cap: usize,
    ) -> Result<RunResult, String> {
        assert_eq!((t, cap), (TEARDOWN_TIMEOUT, OUTPUT_CAP));
        self.0.borrow_mut().push((argv.to_vec(), cwd.to_path_buf()));
        Ok(RunResult {
            exit_code: Some(0),
            timed_out: false,
            output: "ok".into(),
            truncated: false,
        })
    }
}

#[test]
fn teardown_now_runs_only_a_trusted_plan_with_the_limits() {
    let fake = Fake(Default::default());
    let wt = Path::new("/work/app-7");
    let r = teardown_now(&fake, &TeardownPlan::Untrusted, wt).unwrap();
    assert_eq!((r.plan, r.result), ("untrusted", None));
    let r = teardown_now(&fake, &TeardownPlan::None, wt).unwrap();
    assert_eq!(r.plan, "none");
    assert!(fake.0.borrow().is_empty());
    let r = teardown_now(&fake, &TeardownPlan::Run("make down".into()), wt).unwrap();
    assert_eq!(r.plan, "ran");
    let calls = fake.0.borrow();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].1, wt);
    assert_eq!(calls[0].0.last().map(String::as_str), Some("make down"));
}

#[test]
fn reads_the_verify_with_its_policy_and_time_limit() {
    let verify = |text: &str, platform: &str| {
        let l = parse(FILE, text, platform);
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        let v = l.config.verify.unwrap();
        (v.command, v.policy, v.timeout_minutes)
    };
    let plain = r#"{"verify": "make check"}"#;
    assert_eq!(
        verify(plain, "linux"),
        ("make check".into(), VerifyPolicy::Report, 10)
    );
    let full = r#"{"verify": {"default": "d", "windows": "w"},
        "verifyPolicy": "return", "verifyTimeoutMinutes": 120}"#;
    assert_eq!(
        verify(full, "windows"),
        ("w".into(), VerifyPolicy::Return, 120)
    );
    let low = r#"{"verify": {"default": "d", "windows": "w"},
        "verifyPolicy": "report", "verifyTimeoutMinutes": 1}"#;
    assert_eq!(verify(low, "macos"), ("d".into(), VerifyPolicy::Report, 1));
}

#[test]
fn a_verify_missing_for_the_platform_is_skipped_with_one_warning() {
    let text = r#"{"verify": {"linux": "make"}, "verifyPolicy": "x", "verifyTimeoutMinutes": 0}"#;
    let l = parse(FILE, text, "macos");
    assert_eq!(l.config.verify, None);
    assert_eq!(
        l.warnings,
        [format!("{FILE}: verify: no command for macos; skipped")]
    );
}

#[test]
fn an_invalid_verify_is_dropped_with_a_warning() {
    let l = parse(FILE, r#"{"verify": 3, "setup": "make"}"#, "linux");
    assert_eq!(l.config.verify, None);
    assert_eq!(l.config.setup.as_deref(), Some("make"));
    assert_eq!(
        l.warnings,
        [format!(
            "{FILE}: verify: a command must be a string or an object"
        )]
    );
}

#[test]
fn an_invalid_verify_policy_reports_with_a_warning() {
    for value in [r#""fail""#, "1"] {
        let text = format!(r#"{{"verify": "v", "verifyPolicy": {value}}}"#);
        let l = parse(FILE, &text, "linux");
        assert_eq!(l.config.verify.unwrap().policy, VerifyPolicy::Report);
        let why = r#"verifyPolicy: expected "report" or "return"; using "report""#;
        assert_eq!(l.warnings, [format!("{FILE}: {why}")], "{value}");
    }
}

#[test]
fn an_invalid_verify_time_limit_is_ten_minutes_with_a_warning() {
    for value in ["0", "121", "-1", "1.5", r#""5""#] {
        let text = format!(r#"{{"verify": "v", "verifyTimeoutMinutes": {value}}}"#);
        let l = parse(FILE, &text, "linux");
        assert_eq!(l.config.verify.unwrap().timeout_minutes, 10, "{value}");
        let why = "verifyTimeoutMinutes: expected a whole number from 1 to 120; using 10";
        assert_eq!(l.warnings, [format!("{FILE}: {why}")], "{value}");
    }
}

#[test]
fn the_verify_settings_without_a_verify_change_nothing() {
    let text = r#"{"verifyPolicy": "x", "verifyTimeoutMinutes": 0}"#;
    let l = parse(FILE, text, "linux");
    assert_eq!(l.config, ProjectConfig::default());
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
}
