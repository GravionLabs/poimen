//! `gh` runs against the host of the repository: no `GH_HOST` for github.com, the host of a
//! GitHub Enterprise Server repository otherwise, and a cache per host.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;
use std::time::Duration;

use serde_json::json;

use crate::github::{Client, GhError, Output, Repo, Runner, is_github_com};
use crate::test_dir::TestDir;

const GHES: &str = "ghe.example.com";
const OK: &str =
    "HTTP/2.0 200 OK\r\nContent-Type: application/json\r\nEtag: W/\"abc\"\r\n\r\n{\"n\":1}";

/// Answers in order and records, per call, the host it was started for (`None`: plain `gh`).
struct Fake {
    answers: RefCell<VecDeque<Output>>,
    calls: RefCell<Vec<Vec<String>>>,
    hosts: RefCell<Vec<Option<String>>>,
}

impl Fake {
    fn answer(&self, host: Option<&str>, args: &[String]) -> io::Result<Output> {
        self.hosts.borrow_mut().push(host.map(str::to_owned));
        self.calls.borrow_mut().push(args.to_vec());
        Ok(self
            .answers
            .borrow_mut()
            .pop_front()
            .expect("unexpected gh call"))
    }
}

impl Runner for &Fake {
    fn gh(&self, args: &[String]) -> io::Result<Output> {
        self.answer(None, args)
    }
    fn gh_on(&self, host: &str, args: &[String]) -> io::Result<Output> {
        self.answer(Some(host), args)
    }
    fn gh_input(&self, args: &[String], _input: &str) -> io::Result<Output> {
        self.answer(None, args)
    }
    fn gh_input_on(&self, host: &str, args: &[String], _input: &str) -> io::Result<Output> {
        self.answer(Some(host), args)
    }
    fn now(&self) -> Duration {
        Duration::from_secs(1_000_000)
    }
}

fn out(code: i32, stdout: &str, stderr: &str) -> Output {
    Output {
        code: Some(code),
        stdout: stdout.into(),
        stderr: stderr.into(),
    }
}

fn fake(answers: Vec<Output>) -> Fake {
    Fake {
        answers: RefCell::new(answers.into()),
        calls: RefCell::new(vec![]),
        hosts: RefCell::new(vec![]),
    }
}

fn client<'a>(f: &'a Fake, tag: &str) -> (Client<&'a Fake>, TestDir) {
    let dir = TestDir::new(&format!("poimen-gh-host-{tag}-"));
    (Client::new(f, dir.to_path_buf()), dir)
}

fn ghes_repo() -> Repo {
    Repo {
        host: GHES.into(),
        owner: "o".into(),
        name: "r".into(),
    }
}

fn argv(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| (*p).to_owned()).collect()
}

#[test]
fn github_com_calls_run_without_a_host() {
    let f = fake(vec![
        out(0, OK, ""),
        out(0, "{\"data\":{}}", ""),
        out(0, "x", ""),
        out(0, "y", ""),
        out(0, "z", ""),
        out(0, "w", ""),
    ]);
    let (c, _dir) = client(&f, "com");
    c.rest("github.com", "repos/o/r").unwrap();
    c.graphql("github.com", "query", &json!({})).unwrap();
    c.read("github.com", &argv(&["pr", "list"])).unwrap();
    c.read_fresh("GitHub.com", &argv(&["pr", "view"])).unwrap();
    let repo = Repo::github_com("o", "r");
    c.mutate(&repo, &argv(&["pr", "edit"])).unwrap();
    c.mutate_input(&repo, &argv(&["issue", "create"]), "body")
        .unwrap();
    assert_eq!(*f.hosts.borrow(), vec![None; 6]);
}

#[test]
fn a_ghes_repository_runs_every_call_with_its_host() {
    let f = fake(vec![
        out(0, OK, ""),
        out(0, "{\"data\":{}}", ""),
        out(0, "x", ""),
        out(0, "y", ""),
        out(0, "z", ""),
        out(0, "w", ""),
    ]);
    let (c, _dir) = client(&f, "ghes");
    c.rest(GHES, "repos/o/r").unwrap();
    c.graphql(GHES, "query", &json!({})).unwrap();
    c.read(GHES, &argv(&["pr", "list"])).unwrap();
    c.read_fresh(GHES, &argv(&["pr", "view"])).unwrap();
    c.mutate(&ghes_repo(), &argv(&["pr", "edit"])).unwrap();
    c.mutate_input(&ghes_repo(), &argv(&["issue", "create"]), "body")
        .unwrap();
    assert_eq!(*f.hosts.borrow(), vec![Some(GHES.to_owned()); 6]);
}

#[test]
fn the_rest_cache_is_kept_per_host() {
    let f = fake(vec![out(0, OK, ""), out(0, OK, "")]);
    let (c, _dir) = client(&f, "cache");
    c.rest("github.com", "repos/o/r").unwrap();
    c.rest(GHES, "repos/o/r").unwrap();
    assert_eq!(*f.hosts.borrow(), vec![None, Some(GHES.to_owned())]);
    // Both answers are cached now: no further call.
    c.rest("github.com", "repos/o/r").unwrap();
    c.rest(GHES, "repos/o/r").unwrap();
    assert_eq!(f.calls.borrow().len(), 2);
}

#[test]
fn a_write_drops_the_cache_of_its_own_host_only() {
    let f = fake(vec![
        out(0, OK, ""),
        out(0, OK, ""),
        out(0, "", ""),
        out(0, OK, ""),
    ]);
    let (c, _dir) = client(&f, "invalidate");
    c.rest("github.com", "repos/o/r").unwrap();
    c.rest(GHES, "repos/o/r").unwrap();
    c.mutate(&ghes_repo(), &argv(&["issue", "edit"])).unwrap();
    c.rest("github.com", "repos/o/r").unwrap();
    assert_eq!(f.calls.borrow().len(), 3, "github.com is still cached");
    c.rest(GHES, "repos/o/r").unwrap();
    assert_eq!(f.calls.borrow().len(), 4, "the GHES entry is gone");
}

#[test]
fn not_logged_in_names_a_ghes_host_and_checks_its_login() {
    let f = fake(vec![
        out(
            4,
            "",
            "gh: To get started with GitHub CLI, please run:  gh auth login",
        ),
        out(1, "", "You are not logged into any GitHub hosts."),
    ]);
    let (c, _dir) = client(&f, "login");
    assert_eq!(
        c.rest(GHES, "repos/o/r"),
        Err(GhError::NotLoggedIn {
            host: Some(GHES.into())
        })
    );
    assert_eq!(*f.hosts.borrow(), vec![Some(GHES.to_owned()); 2]);
    assert_eq!(f.calls.borrow()[1], ["auth", "status"]);
    assert_eq!(
        serde_json::to_value(GhError::NotLoggedIn {
            host: Some(GHES.into())
        })
        .unwrap(),
        json!({"kind": "not-logged-in", "host": GHES})
    );
}

#[test]
fn github_com_is_recognized_in_any_case() {
    assert!(is_github_com("github.com"));
    assert!(is_github_com("GitHub.com"));
    assert!(!is_github_com("ghe.example.com"));
    assert!(!is_github_com("github.com.evil.example"));
}
