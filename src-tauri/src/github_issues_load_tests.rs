//! Tests of the issue list read from the mirror, with its GraphQL fallback, and of the stale marks
//! the issue writes set.

use super::*;
use crate::github::Output;
use crate::test_dir::TestDir;
use pinax::{Blocker, IssueRef, PullRequestState, State};
use std::io;
use std::sync::Mutex;

/// Answers GraphQL by the kind of query and records each query; other `gh` calls answer as a write.
struct Gh {
    cache: TestDir,
    issues: Value,
    pulls: Value,
    queries: Mutex<Vec<String>>,
}

fn gh(pulls: Value) -> Gh {
    Gh {
        cache: TestDir::new("poimen-issues-load-"),
        issues: serde_json::from_str(include_str!("../fixtures/github-open-issues.json")).unwrap(),
        pulls,
        queries: Mutex::new(vec![]),
    }
}

impl Runner for &Gh {
    fn gh(&self, args: &[String]) -> io::Result<Output> {
        let stdout = match args.get(3).and_then(|q| q.strip_prefix("query=")) {
            Some(query) => {
                self.queries.lock().unwrap().push(query.to_owned());
                if query.contains("pullRequests(states: OPEN") {
                    self.pulls.to_string()
                } else {
                    self.issues.to_string()
                }
            }
            None if args[..2] == ["issue", "view"] => json!({ "body": "loaded" }).to_string(),
            None if args[..2] == ["issue", "create"] => "https://github.com/o/n/issues/42\n".into(),
            None if args.contains(&"--jq".to_owned()) => "1007\n".into(),
            None => String::new(),
        };
        Ok(Output {
            code: Some(0),
            stdout,
            stderr: String::new(),
        })
    }
    fn gh_input(&self, args: &[String], _input: &str) -> io::Result<Output> {
        self.gh(args)
    }
    fn now(&self) -> std::time::Duration {
        std::time::Duration::from_secs(1)
    }
}

impl Gh {
    fn client(&self) -> Client<&Gh> {
        Client::new(self, self.cache.to_path_buf())
    }

    fn issue_queries(&self) -> usize {
        let queries = self.queries.lock().unwrap();
        queries
            .iter()
            .filter(|q| q.contains("issues(states:"))
            .count()
    }
}

/// A mirror holding `listed`; it records the refreshes and marks it is asked for.
#[derive(Default)]
struct Fake {
    listed: Vec<ListedIssue>,
    pulls: Vec<PullRequest>,
    fail_open: bool,
    fail_refresh: bool,
    fail_pulls: bool,
    fail_mark: bool,
    forces: Mutex<Vec<bool>>,
    marked: Mutex<Vec<Vec<u64>>>,
}

struct Open<'a>(&'a Fake);

impl Mirrors for Fake {
    fn open<'a>(&'a self, _repo: &Repo) -> Result<Box<dyn IssueMirror + 'a>, String> {
        if self.fail_open {
            return Err("the store is locked".into());
        }
        Ok(Box::new(Open(self)))
    }
}

impl IssueMirror for Open<'_> {
    fn refresh(&mut self, options: &RefreshOptions) -> Result<(), String> {
        self.0.forces.lock().unwrap().push(options.force);
        if self.0.fail_refresh {
            return Err("GitHub could not be reached".into());
        }
        Ok(())
    }
    fn issues(&self, closed: bool, limit: usize) -> Result<Answer<Vec<ListedIssue>>, String> {
        let wanted = if closed { State::Closed } else { State::Open };
        let result = self.0.listed.iter().filter(|i| i.state == wanted);
        Ok(Answer {
            as_of: Some("2026-12-20T10:00:00Z".into()),
            result: result.take(limit).cloned().collect(),
        })
    }
    fn pulls(&self) -> Result<Vec<PullRequest>, String> {
        if self.0.fail_pulls {
            return Err("the store is locked".into());
        }
        Ok(self.0.pulls.clone())
    }
    fn mark_stale(&mut self, numbers: &[u64]) -> Result<(), String> {
        if self.0.fail_mark {
            return Err("the store is read-only".into());
        }
        self.0.marked.lock().unwrap().push(numbers.to_vec());
        Ok(())
    }
}

fn listed(number: u64, title: &str) -> ListedIssue {
    ListedIssue {
        number,
        title: title.into(),
        level: None,
        author: None,
        state: State::Open,
        state_reason: None,
        milestone: None,
        labels: vec![],
        assignees: vec![],
        created_at: "2026-12-01T00:00:00Z".into(),
        updated_at: "2026-12-01T00:00:00Z".into(),
        closed_at: None,
        parent: None,
        sub_issues: vec![],
        sub_issues_total: 0,
        sub_issues_completed: 0,
        blocked_by: vec![],
        project_items: vec![],
    }
}

fn closed(number: u64) -> ListedIssue {
    ListedIssue {
        state: State::Closed,
        ..listed(number, "Done")
    }
}

/// A pull request that closes the issues `closes`, as `(repository, number)`.
fn pull(number: u64, state: PullRequestState, closes: &[(&str, u64)]) -> PullRequest {
    PullRequest {
        number,
        node_id: format!("PR_{number}"),
        title: "Change".into(),
        state,
        is_draft: false,
        head_ref_name: format!("feat/{number}"),
        base_ref_name: "main".into(),
        author: None,
        author_details: None,
        review_decision: None,
        url: format!("https://github.com/GravionLabs/poimen/pull/{number}"),
        created_at: "2026-12-01T00:00:00Z".into(),
        updated_at: "2026-12-01T00:00:00Z".into(),
        closed_at: None,
        merged_at: None,
        labels: vec![],
        closes: closes
            .iter()
            .map(|(repo, number)| IssueRef {
                repo: (*repo).into(),
                number: *number,
            })
            .collect(),
    }
}

fn blocker(issue: &str, state: Option<State>) -> Blocker {
    Blocker {
        issue: issue.into(),
        state,
    }
}

fn parent(repo: &str, number: u64) -> Option<IssueRef> {
    Some(IssueRef {
        repo: repo.into(),
        number,
    })
}

/// The issues of `fixtures/github-open-issues.json` as the mirror holds them: names in lower case,
/// a parent of this repository without its owner, blockers as `owner/repo#n` with their state.
fn mirrored() -> Vec<ListedIssue> {
    vec![
        ListedIssue {
            labels: vec!["feature".into()],
            milestone: Some("M1".into()),
            sub_issues_total: 3,
            sub_issues_completed: 1,
            ..listed(10, "[Feature] GitHub views")
        },
        ListedIssue {
            labels: vec!["pbi".into(), "ready".into()],
            assignees: vec!["jkaufmann".into(), "octo".into()],
            milestone: Some("M1".into()),
            parent: parent("poimen", 10),
            blocked_by: vec![
                blocker("gravionlabs/poimen#229", None),
                blocker("gravionlabs/poimen#230", Some(State::Closed)),
                blocker("gravionlabs/poimen#231", Some(State::Open)),
            ],
            ..listed(232, "[PBI] Issues tree")
        },
        ListedIssue {
            parent: parent("other", 5),
            ..listed(233, "[Bug] Other")
        },
        ListedIssue {
            labels: vec!["pbi".into()],
            parent: parent("octo/tools", 9),
            sub_issues_total: 2,
            sub_issues_completed: 2,
            ..listed(240, "[PBI] Tools")
        },
    ]
}

fn repos() -> Vec<(String, Repo)> {
    vec![("/r".into(), Repo::github_com("GravionLabs", "poimen"))]
}

fn no_pulls() -> Value {
    json!({"data":{"repository":{"pullRequests":{"nodes":[]}}}})
}

fn issues_of(answer: &[RepoIssues]) -> Vec<Issue> {
    match &answer[0].outcome {
        Outcome::Ok { issues, .. } => issues.clone(),
        Outcome::Error { error } => panic!("no issues: {error:?}"),
    }
}

#[test]
fn a_load_of_an_unchanged_repository_reads_the_mirror_and_sends_no_issue_query() {
    let g = gh(no_pulls());
    let mirror = Fake {
        listed: mirrored(),
        ..Fake::default()
    };

    let answer = load_repos(&g.client(), Some(&mirror), &repos(), false, false);

    assert_eq!(issues_of(&answer).len(), 4);
    assert_eq!(answer[0].as_of.as_deref(), Some("2026-12-20T10:00:00Z"));
    assert_eq!(g.issue_queries(), 0);
    assert_eq!(*mirror.forces.lock().unwrap(), [false]);
}

#[test]
fn the_mirror_gives_the_same_issues_as_graphql() {
    let g = gh(no_pulls());
    let from_graphql = issues_of(&load_repos(
        &g.client(),
        Some(&Fake {
            fail_open: true,
            ..Fake::default()
        }),
        &repos(),
        false,
        false,
    ));
    let from_mirror = issues_of(&load_repos(
        &g.client(),
        Some(&Fake {
            listed: mirrored(),
            ..Fake::default()
        }),
        &repos(),
        false,
        false,
    ));

    assert_eq!(from_mirror, from_graphql);
    assert_eq!(from_mirror[1].blocked_by, [229, 231]);
    assert_eq!(
        from_mirror[1].url,
        "https://github.com/GravionLabs/poimen/issues/232"
    );
    let parents: Vec<_> = from_mirror
        .iter()
        .map(|i| i.parent.as_ref().map(|p| p.repo.as_str()))
        .collect();
    assert_eq!(
        parents,
        [
            None,
            Some("GravionLabs/poimen"),
            Some("GravionLabs/other"),
            Some("octo/tools")
        ]
    );
}

#[test]
fn a_mirror_that_fails_to_open_or_refresh_falls_back_to_graphql() {
    for mirror in [
        Fake {
            fail_open: true,
            ..Fake::default()
        },
        Fake {
            fail_refresh: true,
            listed: mirrored(),
            ..Fake::default()
        },
    ] {
        let g = gh(no_pulls());

        let answer = load_repos(&g.client(), Some(&mirror), &repos(), false, false);

        assert_eq!(issues_of(&answer).len(), 4);
        assert_eq!(answer[0].as_of, None);
        assert_eq!(g.issue_queries(), 1);
        let wire = serde_json::to_value(&answer[0]).unwrap();
        assert_eq!(wire["asOf"], Value::Null);
        assert_eq!(wire["status"], "ok");
    }
}

#[test]
fn force_reaches_the_refresh_of_the_mirror() {
    let g = gh(no_pulls());
    let mirror = Fake::default();

    load_repos(&g.client(), Some(&mirror), &repos(), false, true);

    assert_eq!(*mirror.forces.lock().unwrap(), [true]);
}

#[test]
fn more_issues_than_the_limit_are_cut_and_marked_truncated() {
    let g = gh(no_pulls());
    let mirror = Fake {
        listed: (1..=MAX_ISSUES as u64 + 1)
            .map(|n| listed(n, "x"))
            .collect(),
        ..Fake::default()
    };

    let answer = load_repos(&g.client(), Some(&mirror), &repos(), false, false);

    let Outcome::Ok { issues, truncated } = &answer[0].outcome else {
        panic!("no issues");
    };
    assert_eq!((issues.len(), *truncated), (MAX_ISSUES, true));
}

#[test]
fn open_issues_get_the_open_pull_requests_that_close_them() {
    let pulls = json!({"data":{"repository":{"pullRequests":{"nodes":[
        {"number":401,"url":"https://github.com/GravionLabs/poimen/pull/401","headRefName":"fix/other",
         "closingIssuesReferences":{"nodes":[
            {"number":232,"repository":{"nameWithOwner":"GravionLabs/poimen"}},
            {"number":233,"repository":{"nameWithOwner":"octo/tools"}}]},
         "commits":{"nodes":[]}},
        {"number":402,"url":"https://github.com/GravionLabs/poimen/pull/402","headRefName":"feat/232-tree",
         "closingIssuesReferences":{"nodes":[{"number":232,"repository":{"nameWithOwner":"gravionlabs/poimen"}}]},
         "commits":{"nodes":[]}}]}}}});
    let g = gh(pulls);
    let mirror = Fake {
        listed: mirrored(),
        ..Fake::default()
    };

    let issues = issues_of(&load_repos(
        &g.client(),
        Some(&mirror),
        &repos(),
        false,
        false,
    ));

    let prs: Vec<_> = issues[1]
        .prs
        .iter()
        .map(|p| (p.number, p.state.as_str()))
        .collect();
    assert_eq!(prs, [(401, "OPEN"), (402, "OPEN")]);
    assert!(
        issues[2].prs.is_empty(),
        "a closing reference of another repository"
    );
    assert_eq!(g.issue_queries(), 0);
}

#[test]
fn closed_issues_get_their_pull_requests_from_the_mirror_without_an_issue_query() {
    let g = gh(no_pulls());
    let mirror = Fake {
        listed: vec![closed(3), closed(8)],
        pulls: vec![
            pull(501, PullRequestState::Closed, &[("poimen", 3)]),
            pull(
                500,
                PullRequestState::Merged,
                &[("other", 8), ("poimen", 3)],
            ),
            pull(502, PullRequestState::Open, &[("octo/poimen", 8)]),
        ],
        ..Fake::default()
    };

    let issues = issues_of(&load_repos(
        &g.client(),
        Some(&mirror),
        &repos(),
        true,
        false,
    ));

    let prs: Vec<_> = issues[0]
        .prs
        .iter()
        .map(|p| (p.number, p.state.as_str(), p.checks.state.as_str()))
        .collect();
    assert_eq!(prs, [(500, "MERGED", "none"), (501, "CLOSED", "none")]);
    assert_eq!(
        issues[0].prs[0].url,
        "https://github.com/GravionLabs/poimen/pull/500"
    );
    assert!(
        issues[1].prs.is_empty(),
        "closing references of other repositories"
    );
    assert_eq!(g.issue_queries(), 0);
}

#[test]
fn a_mirror_that_cannot_read_its_pull_requests_falls_back_to_graphql_for_closed_issues() {
    let g = gh(no_pulls());
    let mirror = Fake {
        listed: vec![closed(3)],
        fail_pulls: true,
        ..Fake::default()
    };

    let answer = load_repos(&g.client(), Some(&mirror), &repos(), true, false);

    assert_eq!(answer[0].as_of, None);
    assert_eq!(g.issue_queries(), 1);
}

#[test]
fn with_the_mirror_off_the_issues_come_from_graphql_without_an_as_of() {
    let g = gh(no_pulls());
    let off = load_repos(&g.client(), None, &repos(), false, false);
    let fallback = load_repos(
        &g.client(),
        Some(&Fake {
            fail_open: true,
            ..Fake::default()
        }),
        &repos(),
        false,
        false,
    );

    assert_eq!(off[0].as_of, None);
    assert!(g.issue_queries() > 0);
    assert_eq!(issues_of(&off), issues_of(&fallback));
}

#[test]
fn with_the_mirror_off_a_write_keeps_its_result() {
    let g = gh(no_pulls());
    let client = g.client();
    let repo = Repo::github_com("o", "n");
    let edit = IssueEdit {
        add_labels: vec!["bug".into()],
        ..IssueEdit::default()
    };
    let new = NewIssue {
        title: "New".into(),
        parent: Some(10),
        ..NewIssue::default()
    };

    assert_eq!(
        edit_marked(&client, None, &repo, 7, &edit),
        Ok(EditOutcome::Saved)
    );
    assert_eq!(
        create_marked(&client, None, &repo, &new).map(|c| c.number),
        Ok(42)
    );
}

#[test]
fn each_issue_write_marks_the_numbers_it_wrote_stale() {
    let g = gh(no_pulls());
    let mirror = Fake::default();
    let client = g.client();
    let repo = Repo::github_com("o", "n");
    let edit = IssueEdit {
        add_labels: vec!["bug".into()],
        ..IssueEdit::default()
    };
    let new = NewIssue {
        title: "New".into(),
        parent: Some(10),
        ..NewIssue::default()
    };

    edit_marked(&client, Some(&mirror), &repo, 7, &edit).unwrap();
    action_marked(&client, Some(&mirror), &repo, 7, IssueAction::Completed).unwrap();
    create_marked(&client, Some(&mirror), &repo, &new).unwrap();
    change_parent_marked(&client, Some(&mirror), &repo, 7, Some(3), 10).unwrap();

    assert_eq!(
        *mirror.marked.lock().unwrap(),
        [vec![7], vec![7], vec![42, 10], vec![7, 3, 10]]
    );
}

#[test]
fn an_edit_that_wrote_nothing_marks_nothing() {
    let g = gh(no_pulls());
    let mirror = Fake::default();
    let edit = IssueEdit {
        body: Some("mine".into()),
        expected_body: Some("an older body".into()),
        ..IssueEdit::default()
    };

    let out = edit_marked(
        &g.client(),
        Some(&mirror),
        &Repo::github_com("o", "n"),
        7,
        &edit,
    );

    assert!(matches!(out, Ok(EditOutcome::Conflict { .. })));
    assert!(mirror.marked.lock().unwrap().is_empty());
}

#[test]
fn a_failing_mark_leaves_the_result_of_the_write_unchanged() {
    let g = gh(no_pulls());
    let client = g.client();
    let repo = Repo::github_com("o", "n");
    let edit = IssueEdit {
        add_labels: vec!["bug".into()],
        ..IssueEdit::default()
    };
    let new = NewIssue {
        title: "New".into(),
        ..NewIssue::default()
    };
    for mirror in [
        Fake {
            fail_mark: true,
            ..Fake::default()
        },
        Fake {
            fail_open: true,
            ..Fake::default()
        },
    ] {
        assert_eq!(
            edit_marked(&client, Some(&mirror), &repo, 7, &edit),
            Ok(EditOutcome::Saved)
        );
        assert_eq!(
            action_marked(&client, Some(&mirror), &repo, 7, IssueAction::Reopen),
            Ok(())
        );
        assert_eq!(
            create_marked(&client, Some(&mirror), &repo, &new).map(|c| c.number),
            Ok(42)
        );
        assert_eq!(
            change_parent_marked(&client, Some(&mirror), &repo, 7, None, 10),
            Ok(())
        );
    }
}
