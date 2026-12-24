use super::*;
use crate::backend_fake::FakeBackend;
use crate::test_dir::TestDir;

/// A runner with a fixed argument, whose program is `my-loop`.
fn runner() -> Runner {
    Runner {
        name: "Loop".into(),
        command: vec!["my-loop".into(), "run".into()],
        targets: vec![TargetKind::Issues, TargetKind::Milestone],
        watch_args: vec!["--keep".into(), "going on".into()],
        missing_hint: None,
    }
}

fn milestone(name: &str) -> Request {
    Request {
        runner: Some("Loop".into()),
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

/// A directory with an executable named `my-loop`, as a `PATH`.
fn path_with_loop() -> (TestDir, String) {
    let dir = TestDir::new("poimen-deliver-");
    let name = if cfg!(windows) {
        "my-loop.cmd"
    } else {
        "my-loop"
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
fn every_milestone_title_is_one_argument_after_those_of_the_command() {
    for title in ["M016", "M016 (0.34.0)", "Größe & Farbe", "-v; ls $(x)"] {
        assert_eq!(args(&runner(), &milestone(title)).unwrap(), ["run", title]);
    }
    assert_eq!(
        args(&runner(), &milestone(" 1.0 ")).unwrap(),
        ["run", "1.0"]
    );
}

#[test]
fn issue_targets_are_one_argument_each() {
    assert_eq!(
        args(&runner(), &issues(&[12, 15])).unwrap(),
        ["run", "12", "15"]
    );
}

#[test]
fn an_empty_title_or_one_with_a_control_character_is_rejected() {
    for name in ["", "  ", "a\nls", "a\rls", "a\tb", "\u{1b}[A", "a\u{85}b"] {
        assert!(args(&runner(), &milestone(name)).is_err(), "{name:?}");
    }
}

#[test]
fn a_bad_issue_list_is_rejected() {
    assert!(args(&runner(), &issues(&[])).is_err());
    assert!(args(&runner(), &issues(&[12, 0])).is_err());
}

#[test]
fn watching_adds_the_arguments_of_the_runner_after_the_target() {
    let request = Request {
        watch: true,
        ..issues(&[12])
    };
    assert_eq!(
        args(&runner(), &request).unwrap(),
        ["run", "12", "--keep", "going on"]
    );
}

#[test]
fn the_command_line_quotes_each_argument_for_the_shell() {
    let request = Request {
        watch: true,
        ..milestone("Bob's; ls")
    };
    let line = |kind| line(&runner(), &request, None, kind);
    assert_eq!(
        line(ShellKind::Posix).unwrap(),
        r#"my-loop run 'Bob'"'"'s; ls' --keep 'going on'"#
    );
    assert_eq!(
        line(ShellKind::PowerShell).unwrap(),
        "my-loop run 'Bob''s; ls' --keep 'going on'"
    );
    assert!(line(ShellKind::Cmd).is_err());
}

#[test]
fn a_program_path_with_a_space_is_called_in_powershell() {
    let runner = Runner {
        command: vec![r"C:\Program Files\x\loop.exe".into()],
        ..runner()
    };
    assert_eq!(
        line(&runner, &milestone("M016"), None, ShellKind::PowerShell).unwrap(),
        r"& 'C:\Program Files\x\loop.exe' M016"
    );
}

#[test]
fn a_batch_file_gets_no_title_that_cmd_would_read_as_a_command() {
    let line = |program: &str, title: &str| {
        let program = Some(Path::new(program));
        line(&runner(), &milestone(title), program, ShellKind::PowerShell)
    };
    for title in ["a&calc", "a|calc", "%PATH%", "a \"& calc"] {
        let refused = line("my-loop.CMD", title).unwrap_err();
        assert!(refused.contains("batch file"), "{refused}");
        assert!(line("my-loop.exe", title).is_ok(), "{title}");
    }
    assert!(line("my-loop.cmd", "Search & Replace").is_ok());
}

#[test]
fn a_runner_must_be_configured_and_take_the_target() {
    let only_issues = Runner {
        targets: vec![TargetKind::Issues],
        ..runner()
    };
    let runners = [only_issues];
    let error = |request: &Request| {
        plan(
            "/nonexistent-dir",
            &runners,
            request,
            NOTHING,
            ShellKind::Posix,
        )
        .error
    };
    assert_eq!(error(&issues(&[1])), None);
    assert_eq!(
        error(&milestone("M1")).as_deref(),
        Some("the runner \"Loop\" does not take a milestone")
    );
    let unknown = Request {
        runner: Some("other".into()),
        ..issues(&[1])
    };
    assert_eq!(
        error(&unknown).as_deref(),
        Some("no runner named \"other\" in the settings")
    );
}

#[test]
fn a_request_without_watch_parses_as_off() {
    let request: Request =
        serde_json::from_str(r#"{"target": {"kind": "milestone", "name": "M2"}}"#).unwrap();
    assert!(!request.watch);
    assert_eq!(request.runner, None);
}

#[test]
fn the_tab_is_named_after_the_target() {
    assert_eq!(tab_name(&milestone("M016")), "deliver M016");
    assert_eq!(tab_name(&issues(&[12, 15])), "deliver #12,#15");
}

#[test]
fn the_program_is_found_on_the_path_or_at_its_absolute_path() {
    let (dir, path) = path_with_loop();
    let available = |command: &str, path: &str| {
        let runner = Runner {
            command: vec![command.into()],
            ..runner()
        };
        let request = milestone("M1");
        let plan = plan(
            "/nonexistent-dir",
            &[runner],
            &request,
            path,
            ShellKind::Posix,
        );
        plan.available
    };
    assert!(available("my-loop", &path));
    assert!(!available("my-loop", NOTHING));
    assert!(!available("other", &path));
    let file = std::fs::read_dir(&*dir).unwrap().next().unwrap().unwrap();
    assert!(available(file.path().to_str().unwrap(), NOTHING));
    assert!(!available(dir.join("gone").to_str().unwrap(), NOTHING));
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
        let out = crate::test_env::command("git", &*dir)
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
    let shown = plan(&root, &[], &milestone("M2"), NOTHING, ShellKind::Posix);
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
        &[runner()],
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
    assert!(calls[2].contains("my-loop run M016"), "{calls:?}");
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
            &[runner()],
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
        &[runner()],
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
        &[runner()],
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
        &[runner()],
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
        &[runner()],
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
        &[runner()],
        &milestone("M016"),
    );
    assert_eq!(result, Err("boom".into()));
}

#[test]
fn an_unknown_runner_starts_nothing() {
    let fake = FakeBackend::default();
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
        &[],
        &milestone("M016"),
    );
    assert!(result.unwrap_err().contains("no runner named"));
    assert!(fake.calls().is_empty());
}

#[test]
fn the_plan_shows_the_command_and_the_missing_program() {
    let plan = |request: &Request| {
        super::plan(
            "/nonexistent-dir",
            &[runner()],
            request,
            NOTHING,
            ShellKind::Posix,
        )
    };
    let good = plan(&milestone("M2"));
    assert!(!good.available);
    assert_eq!(good.base, None);
    assert_eq!(good.command, "my-loop run M2");
    let bad = plan(&milestone("a\nb"));
    assert!(bad.command.is_empty() && bad.error.is_some());
    let without = plan(&Request {
        runner: None,
        ..milestone("M2")
    });
    assert_eq!((without.command.as_str(), without.error), ("", None));
}
