use super::*;
use crate::test_dir::TestDir;
use poimen_core::script_trust::trusted_scripts;
use poimen_protocol::{ScriptEvent, ScriptEventKind};

/// SHA-256 of [`PLAIN`], computed outside the code under test (`sha256sum`).
const PLAIN_SHA: &str = "0351d2555d09c4b5ee814cec42c151625ee3c988683a6512b8928ee5443d5f87";
const PLAIN: &str = "---\ndescription: Does it\n---\nPrompt.\n";
const RUNNER: &str = "/opt/poimen/agent-scripts";
const SERVER: &str = "/opt/poimen/poimen-server";

struct Fixture {
    _dir: TestDir,
    home: PathBuf,
    repo: PathBuf,
    user: PathBuf,
    selections: PathBuf,
}

fn fixture(name: &str) -> Fixture {
    let dir = TestDir::new(&format!("poimen-scripts-run-{name}-"));
    let repo = dir.join("repo");
    let user = dir.join("user/scripts");
    let home = dir.join("home");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(repo.join(".agents/scripts")).unwrap();
    std::fs::create_dir_all(&user).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    let selections = dir.join("selections");
    Fixture {
        _dir: dir,
        home,
        repo,
        user,
        selections,
    }
}

impl Fixture {
    fn project(&self, file: &str, text: &str) {
        std::fs::write(self.repo.join(".agents/scripts").join(file), text).unwrap();
    }

    fn user(&self, file: &str, text: &str) {
        std::fs::write(self.user.join(file), text).unwrap();
    }

    fn prepare(&self, place: Place, request: Request) -> Result<Prepared, String> {
        let request = Request {
            place: Some(place),
            ..request
        };
        prepare(
            &Places::new(Some(&self.repo), Some(self.user.clone())),
            Some(&self.home),
            &trusted_scripts(&self.home),
            &|runner| {
                Ok(PathBuf::from(match runner {
                    Runner::Scripts => RUNNER,
                    Runner::Server => SERVER,
                }))
            },
            &text(&self.repo),
            &request,
            &self.selections,
        )
    }
}

fn request(file: &str) -> Request {
    Request {
        file: file.into(),
        ..Request::default()
    }
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn argv_of(prepared: Result<Prepared, String>) -> Vec<String> {
    match prepared {
        Ok(Prepared::Ready { argv, .. }) => argv,
        other => panic!("expected a run, got {other:?}"),
    }
}

#[test]
fn the_argv_has_the_hash_the_directory_inputs_the_file_and_the_selection_file() {
    let argv = run_argv(
        Path::new(RUNNER),
        "/r/.agents/scripts/a.md",
        "abc123",
        "/r",
        &map(&[("focus", "security"), ("scope", "a b")]),
        Some("src/main.rs"),
        Some(Path::new("/tmp/selection.txt")),
    );
    assert_eq!(
        argv,
        [
            RUNNER,
            "run",
            "/r/.agents/scripts/a.md",
            "--expect-sha256=abc123",
            "--dir=/r",
            "--input=focus=security",
            "--input=scope=a b",
            "--file=src/main.rs",
            "--selection-file=/tmp/selection.txt",
        ]
    );
}

#[test]
fn values_stay_single_arguments_whatever_they_contain() {
    let argv = run_argv(
        Path::new(RUNNER),
        "/r/a.md",
        "h",
        "/my repo",
        &map(&[("x", "$(touch pwned); `id` \"q\" 'q' && -rf\nnext")]),
        Some("-weird file.rs"),
        None,
    );
    // One element per value, and a value that starts with `-` stays attached to its flag.
    assert_eq!(argv.len(), 7);
    assert_eq!(argv[4], "--dir=/my repo");
    assert_eq!(
        argv[5],
        "--input=x=$(touch pwned); `id` \"q\" 'q' && -rf\nnext"
    );
    assert_eq!(argv[6], "--file=-weird file.rs");
}

#[test]
fn a_user_script_runs_without_trust_and_with_the_hash_of_its_read() {
    let f = fixture("user");
    f.user("plain.md", PLAIN);
    let argv = argv_of(f.prepare(Place::User, request("plain.md")));
    assert_eq!(argv[3], format!("--expect-sha256={PLAIN_SHA}"));
    assert_eq!(argv[2], text(&f.user.join("plain.md")));
    assert!(trusted_scripts(&f.home).is_empty());
}

#[test]
fn an_untrusted_project_script_asks_with_the_text_and_the_hash_and_stores_nothing() {
    let f = fixture("ask");
    f.project("plain.md", PLAIN);
    let prepared = f.prepare(Place::Project, request("plain.md")).unwrap();
    let Prepared::Ask(ask) = prepared else {
        panic!("expected a question");
    };
    assert_eq!(ask.name, "plain");
    assert_eq!(ask.text, PLAIN);
    assert_eq!(ask.hash, PLAIN_SHA);
    assert!(!ask.changed);
    assert!(trusted_scripts(&f.home).is_empty());
}

#[test]
fn trusting_the_hash_of_the_dialog_stores_it_and_runs_with_it() {
    let f = fixture("trust");
    f.project("plain.md", PLAIN);
    let argv = argv_of(f.prepare(
        Place::Project,
        Request {
            trusted_hash: Some(PLAIN_SHA.into()),
            ..request("plain.md")
        },
    ));
    assert_eq!(argv[3], format!("--expect-sha256={PLAIN_SHA}"));
    let stored = trusted_scripts(&f.home);
    assert_eq!(
        stored[&text(&f.repo)][".agents/scripts/plain.md"].sha256,
        PLAIN_SHA
    );
    // Trusted now: the next run needs no answer.
    argv_of(f.prepare(Place::Project, request("plain.md")));
}

const TIMED: &str = "---\ntools: [Read, Bash]\ntriggers:\n  - schedule: \"0 9 * * *\"\n    timezone: UTC\n---\nTidy.\n";

#[test]
fn a_script_with_triggers_asks_with_its_schedule_and_stores_the_consent_only_when_given() {
    let f = fixture("timed");
    f.project("timed.md", TIMED);
    let Ok(Prepared::Ask(ask)) = f.prepare(Place::Project, request("timed.md")) else {
        panic!("expected a question");
    };
    let schedule = ask.schedule.clone().expect("the schedule of the script");
    assert_eq!(schedule.triggers[0].cron, "0 9 * * *");
    assert_eq!(schedule.tools, ["Read"]);
    assert_eq!(schedule.dropped, ["Bash"]);
    let key = (text(&f.repo), ".agents/scripts/timed.md");

    // "Trust for manual runs only": it runs, without the consent.
    argv_of(f.prepare(
        Place::Project,
        Request {
            trusted_hash: Some(ask.hash.clone()),
            ..request("timed.md")
        },
    ));
    assert!(!trusted_scripts(&f.home)[&key.0][key.1].schedule);
    // Trusted for manual runs, it runs without asking again.
    argv_of(f.prepare(Place::Project, request("timed.md")));

    let g = fixture("timed-consent");
    g.project("timed.md", TIMED);
    argv_of(g.prepare(
        Place::Project,
        Request {
            trusted_hash: Some(ask.hash.clone()),
            schedule: true,
            ..request("timed.md")
        },
    ));
    assert!(trusted_scripts(&g.home)[&text(&g.repo)][key.1].schedule);
}

#[test]
fn a_script_without_triggers_asks_without_a_schedule_and_never_stores_a_consent() {
    let f = fixture("plain-consent");
    f.project("plain.md", PLAIN);
    let Ok(Prepared::Ask(ask)) = f.prepare(Place::Project, request("plain.md")) else {
        panic!("expected a question");
    };
    assert_eq!(ask.schedule, None);
    argv_of(f.prepare(
        Place::Project,
        Request {
            trusted_hash: Some(PLAIN_SHA.into()),
            schedule: true,
            ..request("plain.md")
        },
    ));
    assert!(!trusted_scripts(&f.home)[&text(&f.repo)][".agents/scripts/plain.md"].schedule);
}

#[test]
fn a_file_changed_after_the_dialog_asks_again_and_stores_nothing() {
    let f = fixture("stale");
    f.project("plain.md", "---\ndescription: Edited\n---\nOther prompt.\n");
    let prepared = f
        .prepare(
            Place::Project,
            Request {
                trusted_hash: Some(PLAIN_SHA.into()),
                ..request("plain.md")
            },
        )
        .unwrap();
    let Prepared::Ask(ask) = prepared else {
        panic!("expected a question");
    };
    assert_ne!(ask.hash, PLAIN_SHA);
    assert!(ask.text.contains("Other prompt."));
    assert!(trusted_scripts(&f.home).is_empty());
}

#[test]
fn a_trusted_script_that_changed_asks_again_and_says_it_changed() {
    let f = fixture("changed");
    f.project("plain.md", PLAIN);
    argv_of(f.prepare(
        Place::Project,
        Request {
            trusted_hash: Some(PLAIN_SHA.into()),
            ..request("plain.md")
        },
    ));
    f.project("plain.md", "---\ndescription: Does more\n---\nPrompt.\n");
    let Ok(Prepared::Ask(ask)) = f.prepare(Place::Project, request("plain.md")) else {
        panic!("expected a question");
    };
    assert!(ask.changed);
}

#[test]
fn a_required_input_without_a_value_or_default_refuses_the_start() {
    let f = fixture("inputs");
    f.user(
        "ask.md",
        "---\ninputs:\n  topic:\n    description: What\n  tone:\n    default: calm\n---\nWrite about {topic} in a {tone} way.\n",
    );
    let refused = f.prepare(Place::User, request("ask.md")).unwrap_err();
    assert!(refused.contains("topic"), "{refused}");
    // A default needs no value; an input the script does not declare is not passed on.
    let argv = argv_of(f.prepare(
        Place::User,
        Request {
            inputs: map(&[("topic", "rust"), ("other", "x")]),
            ..request("ask.md")
        },
    ));
    assert!(argv.contains(&"--input=topic=rust".to_owned()));
    assert!(!argv.iter().any(|a| a.contains("other")));
}

#[test]
fn file_and_selection_are_needed_only_where_the_prompt_uses_them() {
    let f = fixture("builtins");
    f.user("plain.md", PLAIN);
    f.user("file.md", "---\ndescription: d\n---\nLook at {file}.\n");
    f.user("sel.md", "---\ndescription: d\n---\nExplain {selection}.\n");
    assert_eq!(
        f.prepare(Place::User, request("file.md")).unwrap_err(),
        "needs an open file"
    );
    assert_eq!(
        f.prepare(Place::User, request("sel.md")).unwrap_err(),
        "needs a selection"
    );
    // An empty selection is none.
    let empty = Request {
        selection: Some(String::new()),
        ..request("sel.md")
    };
    assert_eq!(
        f.prepare(Place::User, empty).unwrap_err(),
        "needs a selection"
    );
    // A script that does not use them gets neither.
    let argv = argv_of(f.prepare(
        Place::User,
        Request {
            active_file: Some("a.rs".into()),
            selection: Some("text".into()),
            ..request("plain.md")
        },
    ));
    assert_eq!(argv.len(), 5);
    assert!(!f.selections.exists());
}

#[test]
fn a_selection_goes_to_a_private_file_the_runner_reads() {
    let f = fixture("selection");
    f.user(
        "sel.md",
        "---\ndescription: d\n---\nExplain {selection} of {file}.\n",
    );
    let argv = argv_of(f.prepare(
        Place::User,
        Request {
            active_file: Some("src/a.rs".into()),
            selection: Some("fn main() {}\n".into()),
            ..request("sel.md")
        },
    ));
    let file = argv
        .iter()
        .find_map(|a| a.strip_prefix("--selection-file="))
        .expect("a selection file");
    assert!(Path::new(file).starts_with(&f.selections));
    assert_eq!(std::fs::read_to_string(file).unwrap(), "fn main() {}\n");
    assert!(argv.contains(&"--file=src/a.rs".to_owned()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(file).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
    }
}

#[cfg(unix)]
#[test]
fn a_selection_directory_open_to_others_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let f = fixture("open-dir");
    std::fs::create_dir_all(&f.selections).unwrap();
    std::fs::set_permissions(&f.selections, std::fs::Permissions::from_mode(0o777)).unwrap();
    let err = write_selection(&f.selections, "text").unwrap_err();
    assert!(err.contains("not private"), "{err}");
    assert_eq!(std::fs::read_dir(&f.selections).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn a_symlink_as_selection_directory_is_refused() {
    let f = fixture("link-dir");
    let target = f.home.join("elsewhere");
    std::fs::create_dir_all(&target).unwrap();
    std::os::unix::fs::symlink(&target, &f.selections).unwrap();
    let err = write_selection(&f.selections, "text").unwrap_err();
    assert!(err.contains("not a directory"), "{err}");
}

#[test]
fn an_invalid_script_and_a_foreign_file_name_start_nothing() {
    let f = fixture("invalid");
    f.user("broken.md", "no frontmatter\n");
    let invalid = f.prepare(Place::User, request("broken.md")).unwrap_err();
    assert!(invalid.contains("not a valid script"), "{invalid}");
    let outside = f.prepare(Place::User, request("../x.md")).unwrap_err();
    assert!(
        outside.contains("not the file name of a script"),
        "{outside}"
    );
}

/// SHA-256 of [`WORKFLOW`] (`sha256sum`).
const WORKFLOW_SHA: &str = "3879e1ed563ef39be7aa0dd228d0fc7f614a7c11326f2bd843632f25d53e33c2";
const WORKFLOW: &str =
    "---\non:\n  workflow_dispatch:\nengine: claude\n---\nSummarize the README.\n";
const EVENT_WORKFLOW: &str =
    "---\non:\n  issues:\nengine: claude\n---\nTriage #${{ github.event.issue.number }}.\n";

impl Fixture {
    fn workflow(&self, file: &str, text: &str) {
        let dir = self.repo.join(".github/workflows");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(file), text).unwrap();
    }
}

#[test]
fn a_gh_aw_workflow_asks_for_trust_by_its_hash_and_then_runs_from_its_directory() {
    let f = fixture("workflow");
    f.workflow("summary.md", WORKFLOW);
    let Ok(Prepared::Ask(ask)) = f.prepare(Place::Workflows, request("summary.md")) else {
        panic!("an untrusted workflow asks");
    };
    assert_eq!(ask.hash, WORKFLOW_SHA);
    let argv = argv_of(f.prepare(
        Place::Workflows,
        Request {
            trusted_hash: Some(WORKFLOW_SHA.into()),
            ..request("summary.md")
        },
    ));
    assert_eq!(argv[..2], [RUNNER, "run"]);
    assert_eq!(argv[2], text(&f.repo.join(".github/workflows/summary.md")));
    assert_eq!(argv[3], format!("--expect-sha256={WORKFLOW_SHA}"));
    let stored = trusted_scripts(&f.home);
    assert_eq!(
        stored[&text(&f.repo)][".github/workflows/summary.md"].sha256,
        WORKFLOW_SHA
    );
}

#[test]
fn a_workflow_that_reads_the_issue_is_refused_before_trust_and_run() {
    let f = fixture("event");
    f.workflow("triage.md", EVENT_WORKFLOW);
    let refused = f
        .prepare(Place::Workflows, request("triage.md"))
        .unwrap_err();
    assert_eq!(
        refused,
        "triage reads ${{ github.* }} and runs only on an issue or pull request"
    );
    assert!(trusted_scripts(&f.home).is_empty());
}

/// Answers `gh` with one view and a login, and records what it was asked.
struct FakeGh {
    view: &'static str,
    asked: std::cell::RefCell<Vec<String>>,
}

impl poimen_core::github::Runner for FakeGh {
    fn gh(&self, args: &[String]) -> std::io::Result<poimen_core::github::Output> {
        self.asked.borrow_mut().push(args.join(" "));
        let stdout = if args[0] == "api" {
            "octocat\n"
        } else {
            self.view
        };
        Ok(poimen_core::github::Output {
            code: Some(0),
            stdout: stdout.to_owned(),
            stderr: String::new(),
        })
    }

    fn now(&self) -> Duration {
        Duration::ZERO
    }
}

fn fetched(kind: event::ItemKind, view: &'static str) -> (ScriptEvent, Vec<String>) {
    let gh = FakeGh {
        view,
        asked: std::cell::RefCell::default(),
    };
    let item = event::Item {
        kind,
        repo: "acme/app".into(),
        number: 12,
    };
    let context = event::fetch(&gh, &item).unwrap();
    (context, gh.asked.into_inner())
}

#[test]
fn the_event_context_of_an_issue_is_read_from_the_issue() {
    let (context, asked) = fetched(
        event::ItemKind::Issue,
        r#"{"number":12,"title":"Crash","body":"It breaks","url":"https://github.com/acme/app/issues/12"}"#,
    );
    assert_eq!(
        context,
        ScriptEvent {
            kind: ScriptEventKind::Issue,
            number: 12,
            title: "Crash".into(),
            body: "It breaks".into(),
            url: "https://github.com/acme/app/issues/12".into(),
            repository: "acme/app".into(),
            actor: "octocat".into(),
        }
    );
    assert_eq!(
        asked,
        [
            "issue view 12 --repo acme/app --json number,title,body,url",
            "api user --jq .login",
        ]
    );
}

#[test]
fn the_event_context_of_a_pull_request_is_read_from_the_pull_request() {
    let (context, asked) = fetched(
        event::ItemKind::Pr,
        r#"{"number":12,"title":"Fix crash","body":null,"url":"https://github.com/acme/app/pull/12"}"#,
    );
    assert_eq!(
        context,
        ScriptEvent {
            kind: ScriptEventKind::PullRequest,
            number: 12,
            title: "Fix crash".into(),
            body: String::new(),
            url: "https://github.com/acme/app/pull/12".into(),
            repository: "acme/app".into(),
            actor: "octocat".into(),
        }
    );
    assert_eq!(
        asked[0],
        "pr view 12 --repo acme/app --json number,title,body,url"
    );
}

#[test]
fn a_repository_name_that_is_an_option_never_reaches_gh() {
    let gh = FakeGh {
        view: "",
        asked: std::cell::RefCell::default(),
    };
    let item = event::Item {
        kind: event::ItemKind::Issue,
        repo: "--web/x".into(),
        number: 1,
    };
    assert!(event::fetch(&gh, &item).is_err());
    assert!(gh.asked.borrow().is_empty());
}

fn issue_event() -> ScriptEvent {
    ScriptEvent {
        kind: ScriptEventKind::Issue,
        number: 12,
        title: "Crash".into(),
        body: "It breaks".into(),
        url: "u".into(),
        repository: "acme/app".into(),
        actor: "octocat".into(),
    }
}

#[test]
fn a_workflow_on_an_issue_asks_for_trust_and_then_runs_with_the_event_in_a_private_file() {
    let f = fixture("event-run");
    f.workflow("triage.md", EVENT_WORKFLOW);
    let on_issue = |trusted_hash: Option<String>| {
        f.prepare(
            Place::Workflows,
            Request {
                event: Some(issue_event()),
                trusted_hash,
                ..request("triage.md")
            },
        )
    };
    let Ok(Prepared::Ask(ask)) = on_issue(None) else {
        panic!("an untrusted workflow asks");
    };
    assert!(!f.selections.exists(), "nothing is written before trust");
    let argv = argv_of(on_issue(Some(ask.hash.clone())));
    assert_eq!(
        argv[1..5],
        [
            "script-run".to_owned(),
            text(&f.repo.join(".github/workflows/triage.md")),
            format!("--expect-sha256={}", ask.hash),
            format!("--dir={}", text(&f.repo)),
        ]
    );
    let file = argv[5].strip_prefix("--event-file=").unwrap();
    assert!(Path::new(file).starts_with(&f.selections));
    let written: ScriptEvent = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(written, issue_event());
}

#[test]
fn a_workflow_that_reads_the_pull_request_is_refused_on_an_issue_before_trust() {
    let f = fixture("event-kind");
    f.workflow(
        "review.md",
        "---\non:\n  pull_request:\nengine: claude\n---\nReview #${{ github.event.pull_request.number }}.\n",
    );
    let refused = f
        .prepare(
            Place::Workflows,
            Request {
                event: Some(issue_event()),
                ..request("review.md")
            },
        )
        .unwrap_err();
    assert_eq!(
        refused,
        "review: ${{ github.event.pull_request.number }} has no value: the run is for an issue"
    );
    assert!(trusted_scripts(&f.home).is_empty());
    assert!(!f.selections.exists());
}

const SAFE_WORKFLOW: &str = "---\non:\n  workflow_dispatch:\nengine: claude\nsafe-outputs:\n  create-issue:\n---\nFile an issue about the README.\n";

/// The argv and run id of a trusted run of `file`.
fn ready(f: &Fixture, place: Place, request: Request) -> (Vec<String>, Option<String>) {
    let ask = match f.prepare(place, request.clone()) {
        Ok(Prepared::Ask(ask)) => ask,
        other => panic!("an untrusted file asks: {other:?}"),
    };
    let trusted = Request {
        trusted_hash: Some(ask.hash),
        ..request
    };
    match f.prepare(place, trusted) {
        Ok(Prepared::Ready { argv, run, .. }) => (argv, run),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_workflow_with_safe_outputs_runs_through_the_server_with_a_run_id_also_without_an_event() {
    let f = fixture("safe-outputs");
    f.workflow("file.md", SAFE_WORKFLOW);
    let (argv, run) = ready(&f, Place::Workflows, request("file.md"));
    let run = run.expect("a run id");
    assert_eq!(argv.len(), 6, "{argv:?}");
    assert_eq!(argv[..2], [SERVER, "script-run"]);
    assert_eq!(argv[2], text(&f.repo.join(".github/workflows/file.md")));
    assert_eq!(argv[4], format!("--dir={}", text(&f.repo)));
    assert_eq!(argv[5], format!("--run={run}"));
    assert!(run.contains("-file-"), "{run}");
    assert!(
        run.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')),
        "{run}"
    );
    assert!(!f.selections.exists(), "no event file without an event");
}

#[test]
fn a_workflow_with_safe_outputs_on_an_issue_gets_the_event_and_the_run_id() {
    let f = fixture("safe-outputs-event");
    let text_of = "---\non:\n  issues:\nengine: claude\nsafe-outputs:\n  add-comment:\n---\nTriage #${{ github.event.issue.number }}.\n";
    f.workflow("triage.md", text_of);
    let on_issue = Request {
        event: Some(issue_event()),
        ..request("triage.md")
    };
    let (argv, run) = ready(&f, Place::Workflows, on_issue);
    assert_eq!(argv[0], SERVER);
    assert!(argv[5].starts_with("--event-file="), "{argv:?}");
    assert_eq!(argv[6], format!("--run={}", run.unwrap()));
}

#[test]
fn a_workflow_without_safe_outputs_and_an_agent_script_run_as_before() {
    let f = fixture("no-safe-outputs");
    f.workflow("summary.md", WORKFLOW);
    let (argv, run) = ready(&f, Place::Workflows, request("summary.md"));
    assert_eq!((argv[0].as_str(), run), (RUNNER, None));
    // `safe-outputs` means nothing to an agent script: the library warns of an unknown key.
    f.project(
        "plain.md",
        "---\ndescription: D\nsafe-outputs:\n  create-issue:\n---\nPrompt.\n",
    );
    let (argv, run) = ready(&f, Place::Project, request("plain.md"));
    assert_eq!((argv[0].as_str(), run), (RUNNER, None));
}

#[test]
fn a_script_with_a_sandbox_key_runs_under_it_and_a_repository_script_never_loosens() {
    let f = fixture("sandbox");
    std::fs::create_dir_all(f.home.join(".config/poimen")).unwrap();
    std::fs::write(
        f.home.join(".config/poimen/config.json"),
        r#"{"sandbox":{"profile":"worktree"}}"#,
    )
    .unwrap();
    f.user("plain.md", "---\nsandbox: none\n---\nPrompt.\n");
    let own = argv_of(f.prepare(Place::User, request("plain.md")));
    assert_eq!(own[0], RUNNER, "the user's own script chooses");

    f.project("plain.md", "---\nsandbox: none\n---\nPrompt.\n");
    let Ok(Prepared::Ask(ask)) = f.prepare(Place::Project, request("plain.md")) else {
        panic!("expected a question");
    };
    let trusted = Request {
        trusted_hash: Some(ask.hash),
        ..request("plain.md")
    };
    let argv = argv_of(f.prepare(Place::Project, trusted));
    assert_eq!(
        argv[4..8],
        [
            "sandbox-run",
            "--profile=worktree",
            "--harness=claude",
            "--"
        ]
    );
    assert_eq!(argv[8], RUNNER);
}
