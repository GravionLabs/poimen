use super::*;
use poimen_core::github::Output;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;
use std::time::Duration;

const LIST: &str = include_str!("../fixtures/azure-pr-list.json");
const POLICIES: &str = include_str!("../fixtures/azure-pr-policies.json");
const CREATED: &str = include_str!("../fixtures/azure-pr-created.json");

/// A fake `az`: answers in order and records every argv.
pub(crate) struct Fake {
    pub answers: RefCell<VecDeque<io::Result<Output>>>,
    pub calls: RefCell<Vec<Vec<String>>>,
}

impl Runner for &Fake {
    fn az(&self, args: &[String]) -> io::Result<Output> {
        self.calls.borrow_mut().push(args.to_vec());
        self.answers
            .borrow_mut()
            .pop_front()
            .expect("unexpected az call")
    }
    fn now(&self) -> Duration {
        Duration::from_secs(1_000_000)
    }
}

pub(crate) fn fake(answers: Vec<io::Result<Output>>) -> Fake {
    Fake {
        answers: RefCell::new(answers.into()),
        calls: RefCell::new(vec![]),
    }
}

pub(crate) fn ok(stdout: &str) -> io::Result<Output> {
    Ok(Output {
        code: Some(0),
        stdout: stdout.into(),
        stderr: String::new(),
    })
}

fn fail(stderr: &str) -> io::Result<Output> {
    Ok(Output {
        code: Some(1),
        stdout: String::new(),
        stderr: stderr.into(),
    })
}

pub(crate) fn repo() -> AzureRepo {
    AzureRepo {
        organization: "acme".into(),
        project: "FLEX Business".into(),
        name: "web".into(),
    }
}

/// No argv word names a secret, a login or a global configuration.
fn assert_no_secret(argv: &[String]) {
    for word in argv {
        let lower = word.to_lowercase();
        for forbidden in [
            "token",
            "pat",
            "password",
            "login",
            "configure",
            "--defaults",
        ] {
            assert!(lower != forbidden, "{word}");
        }
        assert!(!lower.contains("authorization"), "{word}");
    }
}

#[test]
fn repo_of_an_origin_url() {
    assert_eq!(
        AzureRepo::from_url("https://acme@dev.azure.com/acme/FLEX%20Business/_git/web"),
        Some(repo())
    );
    assert_eq!(
        AzureRepo::from_url("git@ssh.dev.azure.com:v3/acme/FLEX%20Business/web"),
        Some(repo())
    );
    assert_eq!(AzureRepo::from_url("https://github.com/o/r"), None);
    assert_eq!(
        repo().pull_url(42),
        "https://dev.azure.com/acme/FLEX%20Business/_git/web/pullrequest/42"
    );
}

/// The shape the frontend reads from `azure_repo` (`taskNumberOf` in `links.ts`).
#[test]
fn the_repo_serializes_as_organization_project_and_name() {
    assert_eq!(
        serde_json::to_value(repo()).unwrap(),
        serde_json::json!({"organization": "acme", "project": "FLEX Business", "name": "web"})
    );
}

#[test]
fn list_argv_asks_for_every_status_of_the_source_branch() {
    let f = fake(vec![ok(LIST), ok(POLICIES)]);
    branch_pull(&Client::new(&f), &repo(), "feat/a").unwrap();
    let calls = f.calls.borrow();
    assert_eq!(
        calls[0],
        [
            "repos",
            "pr",
            "list",
            "--repository",
            "web",
            "--source-branch",
            "refs/heads/feat/a",
            "--status",
            "all",
            "--organization",
            "https://dev.azure.com/acme",
            "--project",
            "FLEX Business",
            "--output",
            "json",
            "--only-show-errors"
        ]
    );
    assert_eq!(
        calls[1],
        [
            "repos",
            "pr",
            "policy",
            "list",
            "--id",
            "41",
            "--organization",
            "https://dev.azure.com/acme",
            "--output",
            "json",
            "--only-show-errors"
        ]
    );
    for call in calls.iter() {
        assert_no_secret(call);
    }
}

#[test]
fn the_newest_active_pull_request_maps_to_the_neutral_shape_with_checks() {
    let f = fake(vec![ok(LIST), ok(POLICIES)]);
    let pull = branch_pull(&Client::new(&f), &repo(), "feat/a")
        .unwrap()
        .unwrap();
    assert_eq!(
        (pull.number, pull.state.as_str(), pull.is_draft),
        (41, "open", true)
    );
    assert_eq!(pull.title, "Add the thing");
    assert_eq!(
        pull.url,
        "https://dev.azure.com/acme/FLEX%20Business/_git/web/pullrequest/41"
    );
    assert_eq!(pull.head_sha, "abc123");
    assert_eq!(pull.base_ref, "release/next");
    assert!(!pull.is_cross_repository);
    assert_eq!(pull.mergeable, None);
    assert_eq!(
        (
            pull.checks.state.as_str(),
            pull.checks.passed,
            pull.checks.failed,
            pull.checks.pending
        ),
        ("failing", 1, 2, 2)
    );
}

#[test]
fn status_and_draft_mapping() {
    let node = |status: &str, draft: bool| serde_json::json!({"pullRequestId": 1, "status": status, "isDraft": draft});
    let state = |status: &str| parse_pull(&repo(), &node(status, false)).unwrap().state;
    assert_eq!(state("active"), "open");
    assert_eq!(state("completed"), "merged");
    assert_eq!(state("abandoned"), "closed");
    assert!(parse_pull(&repo(), &node("active", true)).unwrap().is_draft);
    let fork = serde_json::json!({"pullRequestId": 1, "forkSource": {"name": "x"}});
    assert!(parse_pull(&repo(), &fork).unwrap().is_cross_repository);
    assert!(parse_pull(&repo(), &serde_json::json!({"title": "no id"})).is_none());
}

#[test]
fn an_abandoned_pull_request_counts_only_without_another_one() {
    let list = serde_json::json!([
        {"pullRequestId": 3, "status": "abandoned", "creationDate": "2026-12-03"},
        {"pullRequestId": 2, "status": "completed", "creationDate": "2026-12-02"},
        {"pullRequestId": 1, "status": "active", "creationDate": "2026-12-01"},
    ]);
    assert_eq!(pick(&list).unwrap()["pullRequestId"], 2);
    let abandoned = serde_json::json!([
        {"pullRequestId": 3, "status": "abandoned", "creationDate": "2026-12-01"},
        {"pullRequestId": 4, "status": "abandoned", "creationDate": "2026-12-04"},
    ]);
    assert_eq!(pick(&abandoned).unwrap()["pullRequestId"], 4);
    assert!(pick(&serde_json::json!([])).is_none());
}

#[test]
fn a_merged_pull_request_asks_for_no_policies() {
    let list = r#"[{"pullRequestId": 5, "status": "completed", "title": "t"}]"#;
    let f = fake(vec![ok(list)]);
    let pull = branch_pull(&Client::new(&f), &repo(), "feat/a")
        .unwrap()
        .unwrap();
    assert_eq!(
        (pull.state.as_str(), pull.checks.state.as_str()),
        ("merged", "none")
    );
    assert_eq!(f.calls.borrow().len(), 1);
}

#[test]
fn policy_checks_count_each_status() {
    let checks = |v: serde_json::Value| parse_checks(&v).state;
    assert_eq!(checks(serde_json::json!([])), "none");
    assert_eq!(
        checks(serde_json::json!([{"status": "notApplicable"}])),
        "none"
    );
    assert_eq!(
        checks(serde_json::json!([{"status": "approved"}])),
        "passing"
    );
    assert_eq!(
        checks(serde_json::json!([{"status": "approved"}, {"status": "queued"}])),
        "pending"
    );
    assert_eq!(
        checks(serde_json::json!([{"status": "running"}, {"status": "broken"}])),
        "failing"
    );
}

#[test]
fn a_branch_without_pull_request_is_none() {
    let f = fake(vec![ok("[]")]);
    assert_eq!(branch_pull(&Client::new(&f), &repo(), "feat/b"), Ok(None));
}

#[test]
fn open_pull_is_the_newest_active_one() {
    let f = fake(vec![ok(LIST)]);
    assert_eq!(
        open_pull(&Client::new(&f), &repo(), "feat/a").unwrap(),
        Some((41, repo().pull_url(41)))
    );
    let f = fake(vec![ok(r#"[{"pullRequestId": 5, "status": "completed"}]"#)]);
    assert_eq!(
        open_pull(&Client::new(&f), &repo(), "feat/a").unwrap(),
        None
    );
}

#[test]
fn create_argv_names_both_branches_organization_and_project() {
    let a = create_argv(
        &repo(),
        "feat/x",
        "release/next",
        " feat: y ",
        "Why.\n\n- a",
        true,
    )
    .unwrap();
    assert_eq!(
        a,
        [
            "repos",
            "pr",
            "create",
            "--repository",
            "web",
            "--source-branch",
            "feat/x",
            "--target-branch",
            "release/next",
            "--title=feat: y",
            "--description=Why.\n\n- a",
            "--draft",
            "--organization",
            "https://dev.azure.com/acme",
            "--project",
            "FLEX Business",
            "--output",
            "json",
            "--only-show-errors"
        ]
    );
    assert_no_secret(&a);
    assert!(
        !a.iter()
            .any(|s| s.contains("auto-complete") || s.contains("reviewer"))
    );
    let plain = create_argv(&repo(), "feat/x", "main", "t", "  ", false).unwrap();
    assert!(
        !plain
            .iter()
            .any(|s| s.starts_with("--description") || s == "--draft")
    );
}

#[test]
fn create_argv_refuses_a_blank_title_and_option_like_branches() {
    assert!(create_argv(&repo(), "b", "main", "  ", "", false).is_err());
    assert!(create_argv(&repo(), "b", "--web", "t", "", false).is_err());
    assert!(create_argv(&repo(), "-x", "main", "t", "", false).is_err());
    // A title that looks like an option stays the value of --title.
    let a = create_argv(&repo(), "b", "main", "-h", "--x", false).unwrap();
    assert!(a.contains(&"--title=-h".to_owned()) && a.contains(&"--description=--x".to_owned()));
}

#[test]
fn create_runs_once_and_answers_the_web_url() {
    let f = fake(vec![ok(CREATED)]);
    let created = create(
        &Client::new(&f),
        &repo(),
        "feat/x",
        "release/next",
        "feat: y",
        "",
        false,
    )
    .unwrap();
    assert_eq!(created, (42, repo().pull_url(42)));
    assert_eq!(f.calls.borrow().len(), 1);
    let f = fake(vec![ok("not json")]);
    let err = create(&Client::new(&f), &repo(), "b", "main", "t", "", false).unwrap_err();
    assert!(err.contains("Unexpected answer of az"), "{err}");
}

#[test]
fn each_az_error_of_list_and_create() {
    let cases = [
        (
            None,
            AzError::AzMissing,
            "Install it: https://aka.ms/installazurecli",
        ),
        (
            Some("ERROR: 'repos' is misspelled or not recognized by the system."),
            AzError::ExtensionMissing,
            "Run: az extension add --name azure-devops",
        ),
        (
            Some("ERROR: Please run 'az login' to setup account."),
            AzError::NotLoggedIn,
            "Run: az login",
        ),
        (
            Some("Failed to establish a new connection"),
            AzError::Offline,
            "cannot be reached",
        ),
        (
            Some("TF401019: The Git repository with name or identifier web does not exist"),
            AzError::NotFound,
            "not found",
        ),
        (
            Some("ERROR: TF401179: An active pull request for the source and target branch already exists."),
            AzError::Other {
                message: "ERROR: TF401179: An active pull request for the source and target branch already exists.".into(),
            },
            "already exists",
        ),
    ];
    for (answer, expected, text) in cases {
        let answer = || match answer {
            Some(stderr) => fail(stderr),
            None => Err(io::Error::from(io::ErrorKind::NotFound)),
        };
        let f = fake(vec![answer()]);
        assert_eq!(
            branch_pull(&Client::new(&f), &repo(), "feat/a").unwrap_err(),
            expected
        );
        assert!(error_text(&expected).contains(text), "{expected:?}");
        let f = fake(vec![answer()]);
        let err = create(&Client::new(&f), &repo(), "b", "main", "t", "", false).unwrap_err();
        assert_eq!(err, error_text(&expected));
    }
}

#[test]
fn completed_asks_for_the_completed_pull_requests_of_the_repository() {
    let f = fake(vec![ok("[]")]);
    assert_eq!(completed(&Client::new(&f), &repo()).unwrap(), []);
    let calls = f.calls.borrow();
    assert_eq!(
        calls[0],
        [
            "repos",
            "pr",
            "list",
            "--repository",
            "web",
            "--status",
            "completed",
            "--top",
            "500",
            "--organization",
            "https://dev.azure.com/acme",
            "--project",
            "FLEX Business",
            "--output",
            "json",
            "--only-show-errors"
        ]
    );
    assert_no_secret(&calls[0]);
}

#[test]
fn completed_maps_each_usable_entry_to_a_candidate() {
    let head = "0123456789abcdef0123456789ABCDEF01234567";
    let entry = |id: u64, status: &str, source: &str, commit: &str| {
        serde_json::json!({
            "pullRequestId": id,
            "status": status,
            "sourceRefName": source,
            "lastMergeSourceCommit": {"commitId": commit},
        })
    };
    let mut fork = entry(3, "completed", "refs/heads/feat/fork", head);
    fork["forkSource"] = serde_json::json!({"name": "x"});
    let mut own = entry(1, "completed", "refs/heads/feat/a", head);
    own["forkSource"] = Value::Null;
    let list = serde_json::json!([
        own,
        entry(2, "completed", "refs/heads/feat/a", "abc123"),
        fork,
        entry(4, "abandoned", "refs/heads/feat/gone", head),
        entry(5, "active", "refs/heads/feat/open", head),
        entry(6, "completed", "refs/tags/v1", head),
        entry(7, "completed", "refs/heads/feat/b", &"z".repeat(40)),
        {"status": "completed", "sourceRefName": "refs/heads/feat/no-id"},
        {"pullRequestId": 8, "status": "completed"},
    ]);
    let f = fake(vec![ok(&list.to_string())]);
    let pr = |branch: &str, number: u64, head: Option<&str>| MergedPr {
        branch: branch.into(),
        number,
        head: head.map(str::to_owned),
    };
    assert_eq!(
        completed(&Client::new(&f), &repo()).unwrap(),
        [
            pr("feat/a", 1, Some(head)),
            pr("feat/a", 2, None),
            pr("feat/b", 7, None),
        ]
    );
}

#[test]
fn completed_fails_when_az_fails_or_answers_no_list() {
    for answer in [fail("boom"), ok("{}"), ok("nope")] {
        let f = fake(vec![answer]);
        assert!(completed(&Client::new(&f), &repo()).is_err());
    }
}
