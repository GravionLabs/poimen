//! Tests of issue edits and state changes (moved out of `github_issues.rs`).

use super::*;
use crate::test_dir::TestDir;

fn repo() -> Repo {
    Repo::github_com("o", "n")
}

fn argv(edit: &IssueEdit) -> Vec<String> {
    edit_argv(&repo(), 7, edit).unwrap()
}

#[test]
fn edit_argv_has_one_flag_per_value_and_the_body_by_file() {
    let edit = IssueEdit {
        title: Some("  New title ".into()),
        body: Some("x".repeat(500_000)),
        add_labels: vec!["bug".into(), "good first issue".into()],
        remove_labels: vec!["pbi".into()],
        add_assignees: vec!["octo".into()],
        remove_assignees: vec!["jk".into()],
        milestone: Some("M3".into()),
        ..IssueEdit::default()
    };
    let a = argv(&edit);
    assert_eq!(
        a,
        [
            "issue",
            "edit",
            "7",
            "--title",
            "New title",
            "--body-file",
            "-",
            "--add-label",
            "bug",
            "--add-label",
            "good first issue",
            "--remove-label",
            "pbi",
            "--add-assignee",
            "octo",
            "--remove-assignee",
            "jk",
            "--milestone",
            "M3",
            "-R",
            "o/n"
        ]
    );
    assert!(
        a.iter().all(|x| x.len() < 100),
        "the body never goes in argv"
    );
}

#[test]
fn edit_argv_removes_a_milestone_and_refuses_bad_input() {
    let rm = IssueEdit {
        remove_milestone: true,
        ..IssueEdit::default()
    };
    assert_eq!(
        argv(&rm),
        ["issue", "edit", "7", "--remove-milestone", "-R", "o/n"]
    );
    let bad = |e: IssueEdit| edit_argv(&repo(), 7, &e).is_err();
    assert!(bad(IssueEdit::default()));
    assert!(bad(IssueEdit {
        title: Some(" ".into()),
        ..IssueEdit::default()
    }));
    assert!(bad(IssueEdit {
        title: Some("a\nb".into()),
        ..IssueEdit::default()
    }));
    assert!(bad(IssueEdit {
        add_labels: vec!["a,b".into()],
        ..IssueEdit::default()
    }));
    assert!(bad(IssueEdit {
        add_assignees: vec![" ".into()],
        ..IssueEdit::default()
    }));
    assert!(bad(IssueEdit {
        milestone: Some("M1".into()),
        remove_milestone: true,
        ..IssueEdit::default()
    }));
    assert!(bad(IssueEdit {
        milestone: Some(" ".into()),
        ..IssueEdit::default()
    }));
    // An empty body is a valid edit (clears the description).
    assert!(!bad(IssueEdit {
        body: Some(String::new()),
        ..IssueEdit::default()
    }));
}

#[test]
fn action_argv_per_action() {
    let a = |x| action_argv(&repo(), 7, x);
    assert_eq!(
        a(IssueAction::Completed),
        ["issue", "close", "7", "--reason", "completed", "-R", "o/n"]
    );
    assert_eq!(
        a(IssueAction::NotPlanned),
        [
            "issue",
            "close",
            "7",
            "--reason",
            "not planned",
            "-R",
            "o/n"
        ]
    );
    assert_eq!(
        a(IssueAction::Reopen),
        ["issue", "reopen", "7", "-R", "o/n"]
    );
}

#[test]
fn line_endings_alone_are_not_a_conflict() {
    assert!(same_body("a\r\nb", "a\nb"));
    assert!(!same_body("a\nb", "a\nc"));
}

use crate::github::Output;
use std::cell::RefCell;
use std::io;

/// Answers `issue view` with `current` and records every call and stdin.
struct Gh {
    cache: TestDir,
    current: String,
    calls: RefCell<Vec<Vec<String>>>,
    inputs: RefCell<Vec<String>>,
}

fn gh(current: &str) -> Gh {
    Gh {
        cache: TestDir::new("poimen-issues-edit-"),
        current: current.into(),
        calls: RefCell::new(vec![]),
        inputs: RefCell::new(vec![]),
    }
}

impl Runner for &Gh {
    fn gh(&self, args: &[String]) -> io::Result<Output> {
        self.calls.borrow_mut().push(args.to_vec());
        let stdout = if args.get(1).is_some_and(|a| a == "view") {
            json!({ "body": self.current }).to_string()
        } else {
            String::new()
        };
        Ok(Output {
            code: Some(0),
            stdout,
            stderr: String::new(),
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

fn client(g: &Gh) -> Client<&Gh> {
    Client::new(g, g.cache.to_path_buf())
}

fn body_edit(expected: Option<&str>, overwrite: bool) -> IssueEdit {
    IssueEdit {
        body: Some("mine\n".into()),
        expected_body: expected.map(String::from),
        overwrite,
        ..IssueEdit::default()
    }
}

#[test]
fn a_save_with_an_unchanged_body_writes_it_on_stdin() {
    let g = gh("loaded");
    let out = edit_issue(&client(&g), &repo(), 7, &body_edit(Some("loaded"), false));
    assert_eq!(out, Ok(EditOutcome::Saved));
    assert_eq!(g.inputs.borrow().as_slice(), ["mine\n"]);
    let calls = g.calls.borrow();
    assert_eq!(calls[0][..3], ["issue", "view", "7"]);
    assert_eq!(
        calls[1],
        ["issue", "edit", "7", "--body-file", "-", "-R", "o/n"]
    );
}

#[test]
fn a_body_changed_on_github_is_a_conflict_and_nothing_is_written() {
    let g = gh("changed elsewhere");
    let out = edit_issue(&client(&g), &repo(), 7, &body_edit(Some("loaded"), false));
    assert_eq!(
        out,
        Ok(EditOutcome::Conflict {
            current: "changed elsewhere".into()
        })
    );
    assert!(g.inputs.borrow().is_empty());
    assert_eq!(g.calls.borrow().len(), 1, "only the read ran");
}

#[test]
fn overwrite_skips_the_check_and_a_missing_baseline_is_refused() {
    let g = gh("changed elsewhere");
    let out = edit_issue(&client(&g), &repo(), 7, &body_edit(Some("loaded"), true));
    assert_eq!(out, Ok(EditOutcome::Saved));
    assert_eq!(g.calls.borrow().len(), 1, "no read before the write");
    let g = gh("x");
    assert!(edit_issue(&client(&g), &repo(), 7, &body_edit(None, false)).is_err());
    assert!(g.calls.borrow().is_empty());
}

#[test]
fn an_edit_without_a_body_does_not_read_or_use_stdin() {
    let g = gh("x");
    let edit = IssueEdit {
        add_labels: vec!["bug".into()],
        ..IssueEdit::default()
    };
    assert_eq!(
        edit_issue(&client(&g), &repo(), 7, &edit),
        Ok(EditOutcome::Saved)
    );
    assert!(g.inputs.borrow().is_empty());
    assert_eq!(g.calls.borrow().len(), 1);
}

#[test]
fn crlf_in_the_stored_body_is_not_a_conflict() {
    let g = gh("a\r\nb");
    let out = edit_issue(&client(&g), &repo(), 7, &body_edit(Some("a\nb"), false));
    assert_eq!(out, Ok(EditOutcome::Saved));
}
