//! Tests of the pinax store behind [`IssueMirror`] and of the `gh` environment of a refresh.

use super::*;
use crate::test_dir::TestDir;
use std::ffi::OsStr;

fn stored(number: u64, state: State, updated_at: &str) -> pinax::Issue {
    pinax::Issue {
        number,
        title: format!("[PBI] Issue {number}"),
        body: "text".into(),
        author: Some("jkaufmann".into()),
        state,
        state_reason: None,
        milestone: Some("M1".into()),
        labels: vec!["pbi".into()],
        assignees: vec!["octo".into()],
        created_at: "2026-12-01T00:00:00Z".into(),
        updated_at: updated_at.into(),
        closed_at: None,
        parent: None,
        sub_issues: vec![],
        blocked_by: vec![],
        node_id: None,
        author_details: None,
        milestone_details: None,
        label_details: vec![],
        assignee_details: vec![],
        project_items: vec![],
    }
}

#[test]
fn the_pinax_store_lists_the_issues_of_the_state_asked_for_in_the_wire_shape() {
    let root = TestDir::new("poimen-pinax-");
    let mut mirror = Mirror::open_in(&root, "github.com", "GravionLabs", "poimen").unwrap();
    mirror
        .write_issue(&pinax::Issue {
            sub_issues: vec![pinax::IssueRef {
                repo: "poimen".into(),
                number: 12,
            }],
            ..stored(10, State::Open, "2026-12-02T00:00:00Z")
        })
        .unwrap();
    mirror
        .write_issue(&pinax::Issue {
            parent: Some(pinax::IssueRef {
                repo: "poimen".into(),
                number: 10,
            }),
            blocked_by: vec![pinax::IssueRef {
                repo: "poimen".into(),
                number: 11,
            }],
            ..stored(12, State::Open, "2026-12-03T00:00:00Z")
        })
        .unwrap();
    mirror
        .write_issue(&stored(11, State::Closed, "2026-12-04T00:00:00Z"))
        .unwrap();
    let pinax = Pinax(mirror);
    let repo = Repo::github_com("GravionLabs", "poimen");

    let open = pinax.issues(false, 10).unwrap();
    let closed = pinax.issues(true, 10).unwrap();

    let issues: Vec<Issue> = open.result.iter().map(|l| issue_of(&repo, l)).collect();
    assert_eq!(
        issues.iter().map(|i| i.number).collect::<Vec<_>>(),
        [12, 10]
    );
    let pbi = &issues[0];
    assert_eq!(pbi.url, "https://github.com/GravionLabs/poimen/issues/12");
    assert_eq!(pbi.state, "OPEN");
    assert_eq!(
        (pbi.labels.as_slice(), pbi.assignees.as_slice()),
        (&["pbi".to_owned()][..], &["octo".to_owned()][..])
    );
    assert_eq!(
        pbi.parent,
        Some(Parent {
            number: 10,
            repo: "GravionLabs/poimen".into()
        })
    );
    assert!(pbi.blocked_by.is_empty(), "its blocker #11 is closed");
    assert_eq!((issues[1].sub_total, issues[1].sub_completed), (1, 0));
    assert_eq!(closed.result.len(), 1);
    assert_eq!(issue_of(&repo, &closed.result[0]).state, "CLOSED");
}

#[test]
fn a_mark_of_the_pinax_store_makes_the_issues_stale() {
    let root = TestDir::new("poimen-pinax-");
    let mut pinax = Pinax(Mirror::open_in(&root, "github.com", "o", "n").unwrap());

    pinax.mark_stale(&[7, 10]).unwrap();

    let stale = pinax.0.stale().unwrap();
    assert_eq!(stale.numbers.into_iter().collect::<Vec<_>>(), [7, 10]);
}

#[test]
fn gh_is_asked_for_the_host_and_account_given_without_the_token_variables() {
    let command = gh_token_command("ghe.example.com", Some("jdoe"));

    let args: Vec<_> = command.get_args().collect();
    assert_eq!(
        args,
        [
            "auth",
            "token",
            "--hostname",
            "ghe.example.com",
            "--user",
            "jdoe"
        ]
    );
    let removed: Vec<_> = command
        .get_envs()
        .filter(|(_, value)| value.is_none())
        .map(|(name, _)| name)
        .collect();
    for variable in [
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "GH_ENTERPRISE_TOKEN",
        "GITHUB_ENTERPRISE_TOKEN",
    ] {
        assert!(removed.contains(&OsStr::new(variable)), "{variable}");
    }
}

#[test]
fn without_an_account_gh_is_asked_for_the_active_one_of_the_host() {
    let command = gh_token_command("github.com", None);

    let args: Vec<_> = command.get_args().collect();
    assert_eq!(args, ["auth", "token", "--hostname", "github.com"]);
}

#[test]
fn the_token_is_never_part_of_an_error_or_of_debug_output() {
    let token = token_of(true, "gho_secret\n", "").unwrap();
    assert_eq!(token, Token::new("gho_secret"));
    assert!(!format!("{token:?}").contains("gho_secret"));

    let failed = token_of(false, "gho_secret\n", "no oauth token for jdoe\n");
    assert_eq!(failed, Err("no oauth token for jdoe".to_owned()));
    assert_eq!(
        token_of(true, " \n", ""),
        Err("gh printed no token".to_owned())
    );
}
