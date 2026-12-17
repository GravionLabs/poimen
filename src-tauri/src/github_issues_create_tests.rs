//! Tests of issue creation and of sub-issue links (moved out of `github_issues.rs`).

use super::*;
use crate::github::Output;
use crate::test_dir::TestDir;
use std::cell::RefCell;
use std::io;

fn repo() -> Repo {
    Repo {
        host: "github.com".into(),
        owner: "o".into(),
        name: "n".into(),
    }
}

/// Answers `issue create` with a URL, `api .../issues/<n> --jq .id` with `1000 + n`.
struct Rest {
    cache: TestDir,
    calls: RefCell<Vec<Vec<String>>>,
    inputs: RefCell<Vec<String>>,
    fail_post: bool,
}

impl Runner for &Rest {
    fn gh(&self, args: &[String]) -> io::Result<Output> {
        self.calls.borrow_mut().push(args.to_vec());
        let mut stdout = String::new();
        let mut code = Some(0);
        if args[0] == "issue" {
            stdout = "https://github.com/o/n/issues/42\n".into();
        } else if args.contains(&"--jq".to_owned()) {
            let n: u64 = args[1].rsplit('/').next().unwrap().parse().unwrap();
            stdout = format!("{}\n", 1000 + n);
        } else if self.fail_post && args.contains(&"POST".to_owned()) {
            code = Some(1);
        }
        Ok(Output {
            code,
            stdout,
            stderr: if code == Some(1) {
                "boom".into()
            } else {
                String::new()
            },
        })
    }
    fn gh_input(&self, args: &[String], input: &str) -> io::Result<Output> {
        self.inputs.borrow_mut().push(input.into());
        self.gh(args)
    }
    fn now(&self) -> std::time::Duration {
        std::time::Duration::from_secs(1)
    }
}

fn rest(fail_post: bool) -> Rest {
    Rest {
        cache: TestDir::new("poimen-issues-create-"),
        calls: RefCell::new(vec![]),
        inputs: RefCell::new(vec![]),
        fail_post,
    }
}

fn rclient(r: &Rest) -> Client<&Rest> {
    Client::new(r, r.cache.to_path_buf())
}

fn new_issue() -> NewIssue {
    NewIssue {
        title: " Add thing ".into(),
        body: "text\n".into(),
        labels: vec!["pbi".into(), "ui".into()],
        milestone: Some("M3".into()),
        parent: None,
    }
}

#[test]
fn create_argv_has_body_on_stdin_labels_and_milestone() {
    assert_eq!(
        create_argv(&repo(), &new_issue()).unwrap(),
        [
            "issue",
            "create",
            "--title",
            "Add thing",
            "--body-file",
            "-",
            "--label",
            "pbi",
            "--label",
            "ui",
            "--milestone",
            "M3",
            "-R",
            "o/n"
        ]
    );
}

#[test]
fn create_argv_refuses_bad_input() {
    for bad in [
        NewIssue {
            title: "  ".into(),
            ..new_issue()
        },
        NewIssue {
            title: "a\nb".into(),
            ..new_issue()
        },
        NewIssue {
            labels: vec!["a,b".into()],
            ..new_issue()
        },
        NewIssue {
            milestone: Some(" ".into()),
            ..new_issue()
        },
    ] {
        assert!(create_argv(&repo(), &bad).is_err());
    }
}

#[test]
fn the_number_comes_from_the_printed_url() {
    assert_eq!(
        number_of_url("\nhttps://github.com/o/n/issues/42\n"),
        Some(42)
    );
    assert_eq!(number_of_url("nope"), None);
    assert_eq!(number_of_url(""), None);
}

#[test]
fn sub_issue_calls_are_post_and_delete_with_the_id() {
    assert_eq!(
        sub_issue_argv(&repo(), 5, 1007, true),
        [
            "api",
            "-X",
            "POST",
            "repos/o/n/issues/5/sub_issues",
            "-F",
            "sub_issue_id=1007"
        ]
    );
    assert_eq!(
        sub_issue_argv(&repo(), 5, 1007, false),
        [
            "api",
            "-X",
            "DELETE",
            "repos/o/n/issues/5/sub_issue",
            "-F",
            "sub_issue_id=1007"
        ]
    );
}

#[test]
fn creating_a_sub_issue_posts_the_new_issues_id_to_the_parent() {
    let r = rest(false);
    let new = NewIssue {
        parent: Some(5),
        ..new_issue()
    };
    let made = create_issue(&rclient(&r), &repo(), &new).unwrap();
    assert_eq!(made.number, 42);
    assert_eq!(made.url, "https://github.com/o/n/issues/42");
    assert_eq!(r.inputs.borrow().as_slice(), ["text\n"]);
    let calls = r.calls.borrow();
    assert_eq!(calls[1][..2], ["api", "repos/o/n/issues/42"]);
    assert_eq!(
        calls[2],
        [
            "api",
            "-X",
            "POST",
            "repos/o/n/issues/5/sub_issues",
            "-F",
            "sub_issue_id=1042"
        ]
    );
}

#[test]
fn a_top_level_issue_makes_no_rest_call_and_a_link_failure_names_the_issue() {
    let r = rest(false);
    create_issue(&rclient(&r), &repo(), &new_issue()).unwrap();
    assert_eq!(r.calls.borrow().len(), 1);
    let r = rest(true);
    let new = NewIssue {
        parent: Some(5),
        ..new_issue()
    };
    let err = create_issue(&rclient(&r), &repo(), &new).unwrap_err();
    assert!(format!("{err:?}").contains("created #42"));
}

#[test]
fn changing_the_parent_deletes_from_the_old_then_posts_to_the_new() {
    let r = rest(false);
    change_parent(&rclient(&r), &repo(), 9, Some(2), 3).unwrap();
    {
        let calls = r.calls.borrow();
        assert_eq!(calls[1][2..4], ["DELETE", "repos/o/n/issues/2/sub_issue"]);
        assert_eq!(calls[2][2..4], ["POST", "repos/o/n/issues/3/sub_issues"]);
        assert_eq!(calls[2][5], "sub_issue_id=1009");
    }
    let r = rest(false);
    change_parent(&rclient(&r), &repo(), 9, None, 3).unwrap();
    assert_eq!(r.calls.borrow().len(), 2, "no delete without an old parent");
}

#[test]
fn changing_to_itself_or_the_same_parent_is_refused() {
    let r = rest(false);
    assert!(change_parent(&rclient(&r), &repo(), 9, Some(2), 9).is_err());
    assert!(change_parent(&rclient(&r), &repo(), 9, Some(2), 2).is_err());
    assert!(r.calls.borrow().is_empty());
}
