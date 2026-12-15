use super::*;
use poimen_client::protocol::ScriptInputInfo;
use serde_json::json;

const RUNNER: &str = "/home/u/.local/bin/agent-scripts";
const HASH: &str = "abc123";

fn info(name: &str) -> ScriptInfo {
    ScriptInfo {
        path: format!(".agents/scripts/{name}.md"),
        file_name: format!("{name}.md"),
        name: name.to_owned(),
        description: Some("Does it".into()),
        harness: Some("claude".into()),
        triggers: Vec::new(),
        sha256: HASH.into(),
        errors: Vec::new(),
        inputs: Vec::new(),
        uses_file: false,
        uses_selection: false,
        gh_aw: false,
        notices: Vec::new(),
        needs_event: false,
    }
}

fn read(script: ScriptInfo) -> ScriptReadResult {
    ScriptReadResult {
        root: "/srv/app".into(),
        frontmatter: "name: review\n".into(),
        prompt: "Review it.\n".into(),
        script,
        runner: Some(RUNNER.into()),
    }
}

fn trusted(key: &str, hash: &str) -> TrustedScripts {
    poimen_core::script_trust::parse_trusted_scripts(
        &json!({ key: { ".agents/scripts/review.md": hash } }),
    )
}

fn ready(prepared: Prepared) -> (Vec<String>, bool) {
    match prepared {
        Prepared::Ready { argv, trust, .. } => (argv, trust),
        Prepared::Ask(ask) => panic!("asked: {ask:?}"),
    }
}

#[test]
fn a_trusted_script_runs_the_runner_of_the_machine_with_the_hash_of_the_read() {
    let mut script = info("review");
    script.uses_file = true;
    script.inputs = vec![ScriptInputInfo {
        name: "topic".into(),
        description: None,
        default: None,
        required: true,
    }];
    let request = Request {
        inputs: BTreeMap::from([
            ("topic".into(), "-x".into()),
            ("undeclared".into(), "y".into()),
        ]),
        active_file: Some("/srv/app/src/a.rs".into()),
        trusted_hash: None,
        schedule: false,
    };
    let store = trusted("build::/srv/app", HASH);
    let (argv, trust) =
        ready(prepare("build", &read(script), "/srv/app/sub", &store, &request).unwrap());
    assert!(!trust, "already trusted: nothing to store");
    assert_eq!(
        argv,
        [
            RUNNER,
            "run",
            "/srv/app/.agents/scripts/review.md",
            "--expect-sha256=abc123",
            "--dir=/srv/app/sub",
            "--input=topic=-x",
            "--file=/srv/app/src/a.rs",
        ]
    );
}

#[test]
fn only_the_trust_of_that_machine_and_root_counts() {
    let read = read(info("review"));
    for store in [
        trusted("/srv/app", HASH),
        trusted("other::/srv/app", HASH),
        TrustedScripts::new(),
    ] {
        match prepare("build", &read, "/srv/app", &store, &Request::default()).unwrap() {
            Prepared::Ask(ask) => {
                assert_eq!(ask.hash, HASH);
                assert_eq!(ask.path, "/srv/app/.agents/scripts/review.md");
                assert_eq!(ask.text, "---\nname: review\n---\nReview it.\n");
                assert!(!ask.changed);
            }
            other => panic!("expected a question, got {other:?}"),
        }
    }
    let changed = prepare(
        "build",
        &read,
        "/srv/app",
        &trusted("build::/srv/app", "old"),
        &Request::default(),
    )
    .unwrap();
    assert!(matches!(changed, Prepared::Ask(Ask { changed: true, .. })));
    // The answer of the dialog is the hash of this read: it runs and is stored.
    let answered = Request {
        trusted_hash: Some(HASH.into()),
        ..Request::default()
    };
    let (_, trust) = ready(
        prepare(
            "build",
            &read,
            "/srv/app",
            &TrustedScripts::new(),
            &answered,
        )
        .unwrap(),
    );
    assert!(trust);
    // An answer for another content asks again.
    let stale = Request {
        trusted_hash: Some("other".into()),
        ..Request::default()
    };
    assert!(matches!(
        prepare("build", &read, "/srv/app", &TrustedScripts::new(), &stale).unwrap(),
        Prepared::Ask(_)
    ));
}

#[test]
fn a_run_that_cannot_start_is_refused_before_anything_is_created() {
    let store = trusted("build::/srv/app", HASH);
    let refused = |script: ScriptInfo, runner: Option<&str>, request: &Request| {
        let mut r = read(script);
        r.runner = runner.map(str::to_owned);
        prepare("build", &r, "/srv/app", &store, request).unwrap_err()
    };
    let mut selection = info("review");
    selection.uses_selection = true;
    assert_eq!(
        refused(selection, Some(RUNNER), &Request::default()),
        SELECTION_REFUSED
    );
    assert_eq!(
        refused(info("review"), None, &Request::default()),
        "agent-scripts was not found on build"
    );
    let mut invalid = info("review");
    invalid.errors = vec!["harness: missing".into()];
    assert!(refused(invalid, Some(RUNNER), &Request::default()).contains("harness: missing"));
    let mut file = info("review");
    file.uses_file = true;
    assert_eq!(
        refused(file, Some(RUNNER), &Request::default()),
        "needs an open file"
    );
    let mut input = info("review");
    input.inputs = vec![ScriptInputInfo {
        name: "topic".into(),
        description: None,
        default: None,
        required: true,
    }];
    assert_eq!(
        refused(input, Some(RUNNER), &Request::default()),
        "the input topic is required"
    );
    let mut event = info("triage");
    event.needs_event = true;
    assert_eq!(
        refused(event, Some(RUNNER), &Request::default()),
        "triage reads ${{ github.* }} and runs only on an issue or pull request"
    );
}

#[test]
fn a_workflow_of_the_machine_is_read_below_github_workflows_and_a_user_place_is_refused() {
    assert_eq!(
        relative_path(Place::Workflows, "triage.md").unwrap(),
        ".github/workflows/triage.md"
    );
    assert_eq!(
        relative_path(Place::Project, "a.md").unwrap(),
        ".agents/scripts/a.md"
    );
    assert!(relative_path(Place::User, "a.md").is_err());
}

#[test]
fn the_list_has_the_project_scripts_with_the_trust_of_the_machine_only() {
    let listing = ScriptListing {
        root: "/srv/app".into(),
        dir_exists: true,
        scripts: vec![info("review"), info("other")],
        errors: Vec::new(),
    };
    let list = list_rows("build", listing, &trusted("build::/srv/app", HASH));
    assert_eq!(
        list.project_dir.as_deref(),
        Some("/srv/app/.agents/scripts")
    );
    assert!(list.project_dir_exists && list.user.is_empty() && list.user_dir.is_none());
    assert_eq!(list.project[0].path, "/srv/app/.agents/scripts/review.md");
    assert_eq!(list.project[0].trust, Some(ScriptTrust::Trusted));
    assert_eq!(list.project[1].trust, Some(ScriptTrust::Untrusted));
}

#[test]
fn a_trusted_script_with_triggers_needs_the_schedule_consent_of_its_machine() {
    let scheduled = |name: &str| {
        let mut i = info(name);
        i.triggers = vec!["schedule 0 3 * * * (UTC)".into()];
        i
    };
    let listing = ScriptListing {
        root: "/srv/app".into(),
        dir_exists: true,
        scripts: vec![scheduled("review"), scheduled("other"), info("plain")],
        errors: Vec::new(),
    };
    let store = poimen_core::script_trust::parse_trusted_scripts(&json!({
        "build::/srv/app": {
            ".agents/scripts/review.md": {"sha256": HASH, "schedule": true},
            ".agents/scripts/other.md": HASH,
            ".agents/scripts/plain.md": HASH,
        }
    }));
    let list = list_rows("build", listing, &store);
    let needs: Vec<bool> = list
        .project
        .iter()
        .map(|r| r.needs_schedule_consent)
        .collect();
    assert_eq!(needs, [false, true, false]);
}

#[test]
fn a_remote_script_with_a_github_trigger_is_listed_with_the_reason() {
    let with = |name: &str, triggers: &[&str]| {
        let mut i = info(name);
        i.triggers = triggers.iter().map(|t| (*t).to_owned()).collect();
        i
    };
    let github = "github when a workflow run of o/r fails";
    let cron = "schedule 0 3 * * * (UTC)";
    let listing = ScriptListing {
        root: "/srv/app".into(),
        dir_exists: true,
        scripts: vec![
            with("only", &[github]),
            with("both", &[cron, github]),
            with("cron", &[cron]),
        ],
        errors: Vec::new(),
    };
    let store = poimen_core::script_trust::parse_trusted_scripts(&json!({
        "build::/srv/app": {
            ".agents/scripts/only.md": HASH,
            ".agents/scripts/both.md": HASH,
            ".agents/scripts/cron.md": HASH,
        }
    }));
    let rows = list_rows("build", listing, &store).project;
    let why = Some("GitHub triggers do not run for a script on another machine");
    let reasons: Vec<_> = rows.iter().map(|r| r.github_reason.as_deref()).collect();
    assert_eq!(reasons, [why, why, None]);
    // There is nothing to consent to when only a GitHub trigger would be registered.
    let needs: Vec<_> = rows.iter().map(|r| r.needs_schedule_consent).collect();
    assert_eq!(needs, [false, true, true]);
}

#[test]
fn the_dialog_of_a_remote_script_shows_its_schedule_and_its_trust() {
    let mut read = read(info("review"));
    read.frontmatter =
        "name: review\nharness: claude\ntriggers:\n  - schedule: \"0 3 * * *\"\n    timezone: UTC\n"
            .into();
    let ask = ask_of(&read, ScriptTrust::Trusted);
    assert!(ask.trusted && !ask.changed);
    assert_eq!(ask.path, "/srv/app/.agents/scripts/review.md");
    assert_eq!(
        ask.schedule.expect("a schedule").triggers[0].cron,
        "0 3 * * *"
    );
}

#[test]
fn a_server_without_the_requests_is_reported_as_too_old() {
    let e = ClientError::Server {
        code: ErrorCode::UnknownMethod,
        message: "unknown method scripts.list".into(),
    };
    assert_eq!(error_text("build", e), too_old("build"));
}
