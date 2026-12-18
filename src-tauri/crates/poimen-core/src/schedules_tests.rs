use super::*;
use serde_json::json;

fn ms(text: &str) -> u64 {
    u64::try_from(text.parse::<Timestamp>().unwrap().as_millisecond()).unwrap()
}

/// An absolute home on every platform; nothing is created in it.
fn home() -> std::path::PathBuf {
    if cfg!(windows) {
        r"C:\home"
    } else {
        "/srv/home"
    }
    .into()
}

/// A repository directory below `home()`.
fn repo() -> String {
    home().join("repo").display().to_string()
}

fn config(schedules: Value) -> Value {
    json!({
        "tasks": {"modes": [
            {"name": "loop", "command": ["deliver-loop", "{repo}"], "worktree": false},
            {"name": "agent"},
            {"name": "tree", "command": "make"},
            {"name": "nr", "command": ["x", "--issue={nr}"], "worktree": false},
            {"name": "title", "command": "x {title}", "worktree": false},
            {"name": "url", "command": ["x", "{url}"], "worktree": false},
            {"name": "branch", "command": ["x", "{branch}"], "worktree": false},
        ]},
        "schedules": schedules,
    })
}

fn one(mode: &str) -> Value {
    json!({"cron": "0 9 * * *", "timezone": "Europe/Zurich", "dir": repo(), "mode": mode})
}

fn parsed(root: &Value) -> (Schedules, Vec<String>) {
    let mut warnings = Vec::new();
    let out = parse(root, None, &mut warnings);
    (out, warnings)
}

#[test]
fn a_command_mode_without_issue_and_worktree_is_scheduled_with_the_defaults() {
    let mut item = one("loop");
    item["precheck"] = json!(["test", "-f", "x"]);
    item["cron"] = json!(" 0  9 * *  * ");
    let (s, warnings) = parsed(&config(json!([item])));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(!s.paused);
    assert_eq!(s.max_runs_per_day, 24);
    let s = &s.list[0];
    assert_eq!(s.cron, "0 9 * * *");
    assert!(s.enabled);
    assert_eq!(s.precheck.as_deref().unwrap(), ["test", "-f", "x"]);
    assert_eq!(s.key, format!("{}|loop|0 9 * * *|Europe/Zurich", repo()));
    assert_eq!(
        s.command,
        CommandSpec::Argv(vec!["deliver-loop".into(), "{repo}".into()])
    );
}

#[test]
fn modes_that_cannot_be_scheduled_warn_naming_the_schedule() {
    for (mode, why) in [
        ("agent", "has no command"),
        ("tree", "worktree"),
        ("nr", "{nr}"),
        ("title", "{title}"),
        ("url", "{url}"),
        ("branch", "{branch}"),
        ("missing", "no mode \"missing\""),
    ] {
        let (s, warnings) = parsed(&config(json!([one(mode)])));
        assert!(s.list.is_empty(), "{mode}");
        assert_eq!(warnings.len(), 1, "{mode}: {warnings:?}");
        assert!(
            warnings[0].starts_with(&format!("schedules[0] (mode \"{mode}\" in {})", repo())),
            "{}",
            warnings[0]
        );
        assert!(warnings[0].contains(why), "{}", warnings[0]);
    }
}

#[test]
fn invalid_entries_warn_and_the_valid_ones_stay() {
    let with = |key: &str, value: Value| {
        let mut item = one("loop");
        item[key] = value;
        item
    };
    let bad = [
        json!(1),
        with("cron", json!("0 9 * *")),
        with("cron", json!("0 0 9 * * *")),
        with("cron", json!("61 9 * * *")),
        with("timezone", json!("Mars/Base")),
        with("timezone", json!("")),
        with("dir", json!("relative/dir")),
        with("precheck", json!("make")),
        with("precheck", json!([])),
        with("precheck", json!([1])),
        with("enabled", json!("no")),
    ];
    for item in bad {
        let (s, warnings) = parsed(&config(json!([item.clone(), one("loop")])));
        assert_eq!(s.list.len(), 1, "{item}");
        assert_eq!(warnings.len(), 1, "{item}: {warnings:?}");
        assert!(warnings[0].starts_with("schedules[0]"), "{}", warnings[0]);
    }
    let (s, warnings) = parsed(&config(json!([one("loop"), one("loop")])));
    assert_eq!(s.list.len(), 1);
    assert!(warnings[0].contains("twice"));
    let (s, warnings) = parsed(&config(json!({})));
    assert!(s.list.is_empty());
    assert_eq!(warnings, ["schedules must be an array"]);
}

#[test]
fn the_limits_come_from_triggers_and_an_unclear_pause_pauses() {
    let of = |triggers: Value| {
        let (s, w) = parsed(&json!({ "triggers": triggers }));
        (s.paused, s.max_runs_per_day, w.len())
    };
    assert_eq!(
        of(json!({"paused": true, "maxRunsPerDay": 96})),
        (true, 96, 0)
    );
    assert_eq!(of(json!({"maxRunsPerDay": 1})), (false, 1, 0));
    assert_eq!(of(json!({"maxRunsPerDay": 0})), (false, 24, 1));
    assert_eq!(of(json!({"maxRunsPerDay": 97})), (false, 24, 1));
    assert_eq!(of(json!({"paused": "true"})), (true, 24, 1));
    assert_eq!(of(json!([])), (true, 24, 1));
}

#[test]
fn disabled_scripts_switch_off_script_schedules_and_wrong_values_warn() {
    let root = repo();
    let (s, warnings) = parsed(&json!({"triggers": {"disabledScripts": {
        root.clone(): [".agents/scripts/a.md", "./.agents/scripts/b.md", 3],
        "/other": "a.md",
    }}}));
    assert!(!s.script_enabled(&root, ".agents/scripts/a.md"));
    assert!(!s.script_enabled(&root, ".agents/scripts/b.md"));
    assert!(!s.script_enabled(&root, "./.agents/scripts/a.md"));
    assert!(s.script_enabled(&root, ".agents/scripts/c.md"));
    assert!(s.script_enabled("/other", "a.md"));
    assert_eq!(
        warnings,
        [
            "triggers.disabledScripts./other must be an array of script paths; ignored".to_owned(),
            format!("triggers.disabledScripts.{root}: 3 is not a script path; ignored"),
        ]
    );

    let (s, warnings) = parsed(&json!({"triggers": {"disabledScripts": []}}));
    assert!(s.disabled_scripts.is_empty());
    assert_eq!(
        warnings,
        ["triggers.disabledScripts must be an object; ignored"]
    );
    let (s, warnings) = parsed(&json!({"triggers": {"paused": false}}));
    assert!(s.script_enabled(&root, ".agents/scripts/a.md"));
    assert!(warnings.is_empty());
}

#[test]
fn a_leading_tilde_is_the_home() {
    let mut item = one("loop");
    item["dir"] = json!("~/work");
    let home = home();
    let mut warnings = Vec::new();
    let s = parse(&config(json!([item])), Some(&home), &mut warnings);
    assert_eq!(s.list[0].dir, home.join("work").to_string_lossy());
}

#[test]
fn due_times_follow_the_time_zone() {
    let t = Timing::parse("0 9 * * *", "Europe/Zurich").unwrap();
    assert_eq!(
        t.next_after(ms("2026-01-10T00:00:00Z")),
        Some(ms("2026-01-10T08:00:00Z"))
    );
    // A due time is not "after" itself.
    assert_eq!(
        t.next_after(ms("2026-01-10T08:00:00Z")),
        Some(ms("2026-01-11T08:00:00Z"))
    );
    assert_eq!(
        t.latest_between(ms("2026-01-08T00:00:00Z"), ms("2026-01-10T08:00:00Z")),
        Some(ms("2026-01-10T08:00:00Z"))
    );
    assert_eq!(
        t.latest_between(ms("2026-01-10T08:00:00Z"), ms("2026-01-11T07:59:59Z")),
        None
    );
}

#[test]
fn a_skipped_local_time_fires_after_the_gap_and_a_repeated_one_once() {
    // Zurich 2026: 02:00 jumps to 03:00 on March 29, 03:00 falls back to 02:00 on October 25.
    let t = Timing::parse("30 2 * * *", "Europe/Zurich").unwrap();
    let gap = ms("2026-03-29T01:00:00Z");
    assert_eq!(t.next_after(ms("2026-03-28T12:00:00Z")), Some(gap));
    assert_eq!(t.next_after(gap), Some(ms("2026-03-30T00:30:00Z")));
    let first = ms("2026-10-25T00:30:00Z");
    assert_eq!(t.next_after(ms("2026-10-24T12:00:00Z")), Some(first));
    assert_eq!(t.next_after(first), Some(ms("2026-10-26T01:30:00Z")));
    // Also when asked during the second pass of the repeated hour.
    assert_eq!(
        t.next_after(ms("2026-10-25T01:15:00Z")),
        Some(ms("2026-10-26T01:30:00Z"))
    );
}

#[test]
fn an_expression_that_never_matches_has_no_due_time() {
    let t = Timing::parse("0 0 30 2 *", "UTC").unwrap();
    assert_eq!(t.next_after(ms("2026-01-01T00:00:00Z")), None);
}

#[test]
fn the_switches_are_written_into_the_config() {
    let mut other = one("loop");
    other["cron"] = json!("0 10 * * *");
    let text = config(json!([one("loop"), other])).to_string();
    let key = format!("{}|loop|0 10 * * *|Europe/Zurich", repo());
    let off = set_enabled_text(&text, None, &key, false).unwrap();
    let (s, warnings) = parsed(&serde_json::from_str(&off).unwrap());
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        s.list.iter().map(|s| s.enabled).collect::<Vec<_>>(),
        [true, false]
    );
    assert!(set_enabled_text(&text, None, "nope", false).is_err());

    let paused = set_paused_text(&text, true).unwrap();
    assert!(parsed(&serde_json::from_str(&paused).unwrap()).0.paused);
    let again = set_paused_text(&paused, false).unwrap();
    assert!(!parsed(&serde_json::from_str(&again).unwrap()).0.paused);
}

#[test]
fn a_script_switch_writes_disabled_scripts_and_keeps_the_other_keys() {
    let root = repo();
    let text = r#"{
  "theme": "dark",
  "triggers": {"paused": false, "maxRunsPerDay": 5}
}"#;
    let path = ".agents/scripts/nightly.md";
    let disabled = |text: &str| {
        parsed(&serde_json::from_str(text).unwrap())
            .0
            .disabled_scripts
    };

    let off = set_script_enabled_text(text, None, &root, path, false).unwrap();
    assert!(off.contains(r#""theme": "dark""#), "{off}");
    let (s, warnings) = parsed(&serde_json::from_str(&off).unwrap());
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(!s.script_enabled(&root, path));
    assert!(s.script_enabled(&root, ".agents/scripts/other.md"));
    assert_eq!(s.max_runs_per_day, 5);

    // Off twice adds nothing; a second script joins the first.
    let twice = set_script_enabled_text(&off, None, &root, path, false).unwrap();
    let both = set_script_enabled_text(&twice, None, &root, ".agents/scripts/b.md", false).unwrap();
    let json = both.clone();
    assert_eq!(
        disabled(&json)[&root].iter().collect::<Vec<_>>(),
        [".agents/scripts/b.md", path]
    );

    // On removes it, and the root once it has no path left.
    let one_on = set_script_enabled_text(&both, None, &root, path, true).unwrap();
    assert_eq!(disabled(&one_on)[&root].len(), 1);
    let on = set_script_enabled_text(&one_on, None, &root, ".agents/scripts/b.md", true).unwrap();
    assert!(disabled(&on).is_empty());
    assert!(on.contains("maxRunsPerDay"));
}

#[test]
fn a_script_switch_matches_a_root_written_with_a_home_and_refuses_a_bad_shape() {
    let home = home();
    let text = r#"{"triggers": {"disabledScripts": {"~/repo": ["a.md"]}}}"#;
    let on = set_script_enabled_text(text, Some(&home), &repo(), "./a.md", true).unwrap();
    assert!(!on.contains("a.md"), "{on}");
    assert!(
        set_script_enabled_text(
            r#"{"triggers":{"disabledScripts":[]}}"#,
            None,
            "/r",
            "a.md",
            false
        )
        .is_err()
    );
    assert!(set_script_enabled_text("{}", None, "/r", " ", false).is_err());
}

#[test]
fn a_workflow_is_off_until_it_is_switched_on_and_has_the_worktree_profile() {
    let path = ".github/workflows/triage.md";
    let (s, _) = parsed(&json!({}));
    assert!(!s.script_enabled("/r", path));
    assert_eq!(s.sandbox("/r", path), "worktree");

    let on = set_script_enabled_text("{}", None, "/r", path, true).unwrap();
    let (s, warnings) = parsed(&serde_json::from_str(&on).unwrap());
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(s.script_enabled("/r", path));
    assert!(!s.script_enabled("/other", path));

    let off = set_script_enabled_text(&on, None, "/r", path, false).unwrap();
    let (s, _) = parsed(&serde_json::from_str(&off).unwrap());
    assert!(!s.script_enabled("/r", path));
}

#[test]
fn a_workflow_sandbox_is_read_per_workflow_and_an_unknown_one_warns() {
    let (s, warnings) = parsed(&json!({"triggers": {"workflowSandbox": {"/r": {
        ".github/workflows/a.md": "none",
        ".github/workflows/b.md": "open",
    }}}}));
    assert_eq!(s.sandbox("/r", ".github/workflows/a.md"), "none");
    assert_eq!(s.sandbox("/r", ".github/workflows/b.md"), "worktree");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
}

#[test]
fn a_workflow_is_one_however_its_path_is_written() {
    for path in [
        ".github/workflows/a.md",
        "././.github/workflows/a.md",
        ".github//workflows/a.md",
        r".\.github\workflows\a.md",
    ] {
        assert!(is_workflow(path), "{path}");
    }
    assert!(!is_workflow("scripts/.github/workflows/a.md"));
}

#[test]
fn a_workflow_sandbox_is_written_alone_under_the_spelling_of_the_root() {
    let text = r#"{"theme":"dark","triggers":{"paused":true,"workflowSandbox":{"~/repo":{"./.github/workflows/a.md":"none"}}}}"#;
    let path = ".github/workflows/a.md";
    let home = home();
    let out = set_workflow_sandbox_text(text, Some(&home), &repo(), path, "offline").unwrap();
    let config: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(config["theme"], "dark");
    assert_eq!(config["triggers"]["paused"], true);
    assert_eq!(
        config["triggers"]["workflowSandbox"],
        json!({"~/repo": {(path): "offline"}})
    );
    let added = set_workflow_sandbox_text("{}", None, "/r", path, "none").unwrap();
    let (s, _) = parsed(&serde_json::from_str(&added).unwrap());
    assert_eq!(s.sandbox("/r", path), "none");
    assert!(set_workflow_sandbox_text("{}", None, "/r", path, "open").is_err());
    assert!(set_workflow_sandbox_text("{}", None, "/r", "a.md", "none").is_err());
    let broken = r#"{"triggers":{"workflowSandbox":[]}}"#;
    assert!(set_workflow_sandbox_text(broken, None, "/r", path, "none").is_err());
}
