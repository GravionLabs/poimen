use super::*;
use poimen_core::github::Output;
use std::io;
use std::sync::Mutex;
use std::time::Duration;

const ACTIVE: &str = include_str!("../fixtures/azure-pr-active.json");
const POLICIES: &str = include_str!("../fixtures/azure-pr-policies.json");
const ACCOUNT: &str = r#"{"user":{"name":"alan@example.com","type":"user"}}"#;

type Answer = Box<dyn Fn(&[String]) -> io::Result<Output> + Send + Sync>;

/// A fake `az` that answers by argv, since the reads run in parallel.
struct Az {
    answer: Answer,
    calls: Mutex<Vec<Vec<String>>>,
}

impl Runner for &Az {
    fn az(&self, args: &[String]) -> io::Result<Output> {
        self.calls.lock().unwrap().push(args.to_vec());
        (self.answer)(args)
    }
    fn now(&self) -> Duration {
        Duration::from_secs(1_000_000)
    }
}

fn az(answer: impl Fn(&[String]) -> io::Result<Output> + Send + Sync + 'static) -> Az {
    Az {
        answer: Box::new(answer),
        calls: Mutex::new(vec![]),
    }
}

fn output(code: i32, stdout: &str, stderr: &str) -> io::Result<Output> {
    Ok(Output {
        code: Some(code),
        stdout: stdout.into(),
        stderr: stderr.into(),
    })
}

fn is(args: &[String], words: &[&str]) -> bool {
    args.len() >= words.len() && args[..words.len()] == *words
}

fn answers(list: String) -> impl Fn(&[String]) -> io::Result<Output> + Send + Sync {
    move |args| {
        if is(args, &["account", "show"]) {
            output(0, ACCOUNT, "")
        } else if is(args, &["repos", "pr", "policy"]) {
            output(0, POLICIES, "")
        } else {
            output(0, &list, "")
        }
    }
}

fn repo(name: &str) -> AzureRepo {
    AzureRepo {
        organization: "acme".into(),
        project: "FLEX Business".into(),
        name: name.into(),
    }
}

fn roots(names: &[&str]) -> Vec<(String, AzureRepo)> {
    names
        .iter()
        .map(|n| (format!("/src/{n}"), repo(n)))
        .collect()
}

fn pulls_of(outcome: &Outcome) -> &[AzurePull] {
    match outcome {
        Outcome::Ok { pulls } => pulls,
        other => panic!("{other:?}"),
    }
}

#[test]
fn argv_of_the_list_and_the_account() {
    assert_eq!(
        list_argv(&repo("web")),
        [
            "repos",
            "pr",
            "list",
            "--repository",
            "web",
            "--status",
            "active",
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
        account_argv(),
        ["account", "show", "--output", "json", "--only-show-errors"]
    );
}

#[test]
fn rows_of_the_active_pull_requests_newest_first() {
    let f = az(answers(ACTIVE.into()));
    let result = load_repos(&Client::new(&f), roots(&["web"]));
    assert_eq!(result.viewer.as_deref(), Some("alan@example.com"));
    assert_eq!(result.repos[0].repo, "acme/FLEX Business/web");
    let pulls = pulls_of(&result.repos[0].outcome);
    assert_eq!(pulls.iter().map(|p| p.number).collect::<Vec<_>>(), [43, 41]);
    let pull = &pulls[1];
    assert_eq!(pull.title, "Add the thing");
    assert!(!pull.is_draft);
    assert!(pulls[0].is_draft);
    assert_eq!(pull.author.as_deref(), Some("Ada Lovelace"));
    assert_eq!(pull.author_login.as_deref(), Some("ada@example.com"));
    assert_eq!(
        (pull.head_ref.as_str(), pull.base_ref.as_str()),
        ("feat/a", "release/next")
    );
    assert_eq!(
        pull.url,
        "https://dev.azure.com/acme/FLEX%20Business/_git/web/pullrequest/41"
    );
    assert_eq!(pull.review_decision.as_deref(), Some("APPROVED"));
    assert_eq!(pull.review_requests, ["alan@example.com"]);
    assert_eq!(
        pull.checks,
        parse_checks(&serde_json::from_str(POLICIES).unwrap())
    );
    let wire = serde_json::to_value(&result).unwrap();
    let row = &wire["repos"][0]["pulls"][0];
    assert_eq!(wire["repos"][0]["status"], "ok");
    assert!(row.get("additions").is_none() && row.get("deletions").is_none());
}

#[test]
fn a_fork_source_marks_a_cross_repository_pull_request() {
    let list = serde_json::json!([
        {"pullRequestId": 1, "forkSource": {"name": "refs/heads/feat/a"}},
        {"pullRequestId": 2, "forkSource": null},
        {"pullRequestId": 3},
    ]);
    let f = az(answers(list.to_string()));
    let result = load_repos(&Client::new(&f), roots(&["web"]));
    let wire = serde_json::to_value(&result).unwrap();
    let rows = wire["repos"][0]["pulls"].as_array().unwrap();
    let mut marked: Vec<(u64, bool)> = rows
        .iter()
        .map(|r| {
            (
                r["number"].as_u64().unwrap(),
                r["isCrossRepository"].as_bool().unwrap(),
            )
        })
        .collect();
    marked.sort_unstable();
    assert_eq!(marked, [(1, true), (2, false), (3, false)]);
}

#[test]
fn only_the_merge_status_conflicts_marks_a_conflicting_pull_request() {
    let list = serde_json::json!([
        {"pullRequestId": 1, "mergeStatus": "conflicts"},
        {"pullRequestId": 2, "mergeStatus": "succeeded"},
        {"pullRequestId": 3},
    ]);
    let f = az(answers(list.to_string()));
    let result = load_repos(&Client::new(&f), roots(&["web"]));
    let wire = serde_json::to_value(&result).unwrap();
    let mut marked: Vec<(u64, bool)> = wire["repos"][0]["pulls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["number"].as_u64().unwrap(),
                r["conflicting"].as_bool().unwrap(),
            )
        })
        .collect();
    marked.sort_unstable();
    assert_eq!(marked, [(1, true), (2, false), (3, false)]);
}

#[test]
fn a_negative_vote_wins_over_an_approval() {
    let cases: [(&[i64], Option<&str>); 6] = [
        (&[10, -10], Some("CHANGES_REQUESTED")),
        (&[5, -5], Some("CHANGES_REQUESTED")),
        (&[0, 5], Some("APPROVED")),
        (&[10], Some("APPROVED")),
        (&[0], None),
        (&[], None),
    ];
    for (votes, expected) in cases {
        assert_eq!(decision(votes).as_deref(), expected, "{votes:?}");
    }
}

#[test]
fn policies_are_read_for_twenty_pull_requests_only() {
    let list: Vec<Value> = (1..=25)
        .map(|n| {
            serde_json::json!({
                "pullRequestId": n,
                "creationDate": format!("2026-11-{n:02}T00:00:00Z"),
            })
        })
        .collect();
    let f = az(answers(serde_json::to_string(&list).unwrap()));
    let result = load_repos(&Client::new(&f), roots(&["web"]));
    let policies = f
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| is(c, &["repos", "pr", "policy"]))
        .count();
    assert_eq!(policies, 20);
    let pulls = pulls_of(&result.repos[0].outcome);
    assert_eq!(pulls.len(), 25);
    assert_ne!(pulls[19].checks.state, "none");
    assert!(pulls[20..].iter().all(|p| p.checks.state == "none"));
}

#[test]
fn each_repository_has_its_own_error_and_no_account_gives_no_viewer() {
    let f = az(|args| {
        if is(args, &["account", "show"]) || args.contains(&"broken".to_owned()) {
            output(1, "", "ERROR: Please run 'az login' to setup account.")
        } else {
            output(0, "[]", "")
        }
    });
    let result = load_repos(&Client::new(&f), roots(&["web", "broken"]));
    assert_eq!(result.viewer, None);
    assert!(pulls_of(&result.repos[0].outcome).is_empty());
    let wire = serde_json::to_value(&result).unwrap();
    assert_eq!(wire["repos"][1]["status"], "error");
    assert_eq!(wire["repos"][1]["error"]["kind"], "not-logged-in");
    assert!(
        wire["repos"][1]["message"]
            .as_str()
            .unwrap()
            .ends_with("Run: az login")
    );
}

#[test]
fn one_entry_per_remote_and_no_az_without_one() {
    let mut twice = roots(&["web", "api"]);
    twice.push(("/other/clone".into(), repo("WEB")));
    assert_eq!(unique(twice), roots(&["web", "api"]));
    let f = az(|_| panic!("az must not run"));
    let result = load_repos(&Client::new(&f), Vec::new());
    assert!(result.repos.is_empty() && result.viewer.is_none());
}
