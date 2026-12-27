//! The watch of a space on its pull request (#2581) with the fake `gh` of `github.rs`.

use poimen_client::ClientError;
use poimen_client::protocol::{ErrorCode, PrWatchEnd, PrWatchInfo, PrWatchList};

use super::github::Failure;
use super::*;

const POLL: u64 = 5 * MINUTE;
const PULL_7: &str = "repos/o/r/pulls/7";
const PULL_8: &str = "repos/o/r/pulls/8";

/// An open pull request of `o/r` whose head is `sha`, from the repository itself.
fn open(sha: &str) -> Value {
    json!({
        "head": {"sha": sha, "repo": {"id": 1}}, "base": {"repo": {"id": 1}},
        "merged": false, "state": "open",
    })
}

fn with(mut pull: Value, pointer: &str, value: Value) -> Value {
    *pull.pointer_mut(pointer).unwrap() = value;
    pull
}

impl Dirs {
    /// Makes `dir` below the test's directory a git repository with `origin` at `url`.
    fn origin(&self, dir: &str, url: &str) -> String {
        let dir = self.root.join(dir);
        std::fs::create_dir_all(&dir).unwrap();
        for args in [&["init", "-q"][..], &["remote", "add", "origin", url][..]] {
            let status = crate::test_env::command("git", &self.root)
                .args(args)
                .current_dir(&dir)
                .status()
                .unwrap();
            assert!(status.success());
        }
        dir.display().to_string()
    }

    fn pull(&self, path: &str, answer: Value) {
        self.gh.pulls.lock().unwrap().insert(path.into(), answer);
    }

    pub(super) fn server_json(&self) -> Value {
        let text = std::fs::read_to_string(self.root.join("state/server.json")).unwrap();
        serde_json::from_str(&text).unwrap()
    }
}

impl Env<'_> {
    /// A space in the repository of the test.
    fn space(&self) -> String {
        let dir = self.dirs.repo();
        self.client.create_space("s", &dir).unwrap().id
    }

    fn watch(&self, space: &str, number: u64) -> Vec<PrWatchInfo> {
        let params = json!({"space_id": space, "number": number});
        watches(self.client.request("pr_watch.set", params).unwrap())
    }

    fn unwatch(&self, space: &str) -> Vec<PrWatchInfo> {
        let params = json!({"space_id": space});
        watches(self.client.request("pr_watch.set", params).unwrap())
    }

    fn watched(&self) -> Vec<PrWatchInfo> {
        watches(self.client.request("pr_watch.list", json!({})).unwrap())
    }

    fn one_watch(&self) -> PrWatchInfo {
        let mut list = self.watched();
        assert_eq!(list.len(), 1, "{list:?}");
        list.remove(0)
    }

    fn refused(&self, params: Value) -> (ErrorCode, String) {
        match self.client.request("pr_watch.set", params) {
            Err(ClientError::Server { code, message }) => (code, message),
            other => panic!("not refused: {other:?}"),
        }
    }
}

fn watches(result: Value) -> Vec<PrWatchInfo> {
    serde_json::from_value::<PrWatchList>(result)
        .unwrap()
        .watches
}

/// The calls of `gh` for the pull request `path`.
fn reads(d: &Dirs, path: &str) -> usize {
    d.gh.calls().iter().filter(|c| c.ends_with(path)).count()
}

/// A repository of `o/r` and an open pull request 7, at `NINE`.
fn dirs() -> Dirs {
    let d = Dirs::new();
    d.origin("repo", "https://github.com/o/r.git");
    d.pull(PULL_7, open("a1"));
    d.at(NINE);
    d
}

#[test]
fn a_set_answers_the_list_and_stores_the_repository_of_origin() {
    let d = dirs();
    let env = d.start();
    let space = env.space();
    assert!(env.watched().is_empty());
    let answer = env.watch(&space, 7);
    assert_eq!(answer.len(), 1);
    let w = &answer[0];
    assert_eq!(
        (w.space_id.as_str(), w.host.as_str(), w.repo.as_str()),
        (space.as_str(), "github.com", "o/r")
    );
    assert_eq!((w.number, w.since_ms, w.ended), (7, NINE, None));
    assert_eq!(d.server_json()["pr_watches"][0]["number"], 7);
}

#[test]
fn a_refused_set_stores_nothing() {
    let d = dirs();
    let azure = d.origin("azure", "https://dev.azure.com/org/project/_git/r");
    let odd = d.origin("odd", "https://github.com/o/r%20x.git");
    let gone = d.root.join("gone");
    std::fs::create_dir_all(&gone).unwrap();
    let env = d.start();
    let space = env.space();
    let other = |dir: &str| env.client.create_space("x", dir).unwrap().id;
    let plain = d.root.join("home").display().to_string();
    std::fs::create_dir_all(&plain).unwrap();
    let no_repo = other(&plain);
    let azure = other(&azure);
    let odd = other(&odd);
    let removed = other(&gone.display().to_string());
    std::fs::remove_dir(&gone).unwrap();

    for params in [
        json!({"space_id": "s99", "number": 7}),
        json!({"space_id": "s99"}),
    ] {
        assert_eq!(env.refused(params).0, ErrorCode::NotFound);
    }
    let no_github = "origin of the space's directory is no GitHub repository";
    for (space, number, reason) in [
        (&space, 0, "0 is no pull request number"),
        (&removed, 7, "the space has no directory"),
        (&no_repo, 7, no_github),
        (&azure, 7, no_github),
        (&odd, 7, no_github),
    ] {
        assert_eq!(
            env.refused(json!({"space_id": space, "number": number})),
            (ErrorCode::InvalidParams, reason.to_owned())
        );
    }
    assert!(env.watched().is_empty());
    assert!(d.server_json().get("pr_watches").is_none());
}

#[test]
fn a_watch_is_polled_at_the_next_sweep_and_then_every_five_minutes() {
    let d = dirs();
    let env = d.start();
    let space = env.space();
    env.poll(NINE);
    assert!(d.gh.calls().is_empty(), "no watch, no call");
    env.watch(&space, 7);
    env.poll(NINE);
    assert_eq!(reads(&d, PULL_7), 1);
    assert_eq!(env.one_watch().head.as_deref(), Some("a1"));
    assert_eq!(d.server_json()["pr_watches"][0]["head"], "a1");

    d.pull(PULL_7, open("b2"));
    env.poll(NINE + POLL - 1);
    assert_eq!(reads(&d, PULL_7), 1);
    env.poll(NINE + POLL);
    assert_eq!(reads(&d, PULL_7), 2);
    assert_eq!(env.one_watch().head.as_deref(), Some("b2"));

    // An unchanged answer is read with its ETag.
    env.poll(NINE + 2 * POLL);
    assert!(d.gh.calls().last().unwrap().contains("If-None-Match: "));
    assert_eq!(env.one_watch().head.as_deref(), Some("b2"));
}

#[test]
fn a_set_replaces_the_watch_with_fresh_state_and_one_without_a_number_removes_it() {
    let d = dirs();
    d.pull(PULL_8, open("c3"));
    let env = d.start();
    let space = env.space();
    env.watch(&space, 7);
    env.poll(NINE);
    assert!(env.one_watch().head.is_some());
    d.at(NINE + 1);
    let fresh = env.watch(&space, 8);
    assert_eq!(fresh.len(), 1);
    assert_eq!((fresh[0].number, fresh[0].since_ms), (8, NINE + 1));
    env.poll(NINE + 1);
    assert_eq!(reads(&d, PULL_8), 1, "a new watch is due at once");

    assert!(env.unwatch(&space).is_empty());
    assert!(env.unwatch(&space).is_empty(), "off twice");
    assert!(d.server_json().get("pr_watches").is_none());
    let calls = d.gh.calls().len();
    env.poll(NINE + 3 * POLL);
    assert_eq!(d.gh.calls().len(), calls);
}

#[test]
fn a_watch_ends_and_is_not_polled_again_also_after_a_restart() {
    let fork = |pull| with(pull, "/head/repo", json!({"id": 2}));
    let merged = |pull| with(pull, "/merged", json!(true));
    let closed = |pull| with(pull, "/state", json!("closed"));
    for (pull, end) in [
        (closed(open("a1")), PrWatchEnd::Closed),
        (merged(closed(open("a1"))), PrWatchEnd::Merged),
        (fork(open("a1")), PrWatchEnd::Fork),
        (fork(merged(closed(open("a1")))), PrWatchEnd::Fork),
        (
            with(open("a1"), "/head/repo", Value::Null),
            PrWatchEnd::Fork,
        ),
    ] {
        let d = dirs();
        d.pull(PULL_7, pull);
        let env = d.start();
        let space = env.space();
        env.watch(&space, 7);
        env.poll(NINE);
        let w = env.one_watch();
        assert_eq!((w.ended, w.head, w.error), (Some(end), None, None));
        env.poll(NINE + POLL);
        assert_eq!(reads(&d, PULL_7), 1, "{end:?}");
        drop(env);
        let env = d.start();
        assert_eq!(env.one_watch().ended, Some(end));
        env.poll(NINE + 2 * POLL);
        assert_eq!(reads(&d, PULL_7), 1, "{end:?}");
    }
}

#[test]
fn a_404_ends_the_watch_as_not_found() {
    let d = dirs();
    let env = d.start();
    let space = env.space();
    d.gh.fail(Some(Failure::Response(
        "HTTP/2.0 404 Not Found\r\n\r\n{}",
        "gh: Not Found (HTTP 404)",
    )));
    env.watch(&space, 7);
    env.poll(NINE);
    let w = env.one_watch();
    assert_eq!((w.ended, w.error), (Some(PrWatchEnd::NotFound), None));
    let calls = d.gh.calls().len();
    env.poll(NINE + POLL);
    assert_eq!(d.gh.calls().len(), calls);
}

#[test]
fn a_watch_is_there_after_a_restart_and_is_polled_again() {
    let d = dirs();
    let env = d.start();
    let space = env.space();
    env.watch(&space, 7);
    env.poll(NINE);
    let before = env.one_watch();
    drop(env);
    d.pull(PULL_7, open("b2"));
    let env = d.start();
    env.poll(NINE + POLL);
    let after = env.one_watch();
    assert_eq!(after.head.as_deref(), Some("b2"));
    assert_eq!((after.since_ms, after.number), (before.since_ms, 7));
}

#[test]
fn a_failing_gh_keeps_the_watch_with_the_reason_and_a_longer_wait() {
    for (failure, reason) in [
        (Failure::Missing, "gh is not installed"),
        (
            Failure::Stderr("To get started with GitHub CLI, please run:  gh auth login"),
            "gh is not logged in to GitHub",
        ),
        (
            Failure::Stderr("error connecting to api.github.com"),
            "GitHub cannot be reached",
        ),
        (
            Failure::Stderr("gh: API rate limit exceeded (HTTP 403)"),
            "the rate limit of GitHub is reached",
        ),
    ] {
        let d = dirs();
        let env = d.start();
        let space = env.space();
        d.gh.fail(Some(failure));
        env.watch(&space, 7);
        env.poll(NINE);
        let w = env.one_watch();
        assert_eq!((w.error.as_deref(), w.ended), (Some(reason), None));
        let calls = d.gh.calls().len();
        env.poll(NINE + 2 * POLL - 1);
        assert_eq!(d.gh.calls().len(), calls, "{reason}: the wait is doubled");
        d.gh.fail(None);
        env.poll(NINE + 2 * POLL);
        let w = env.one_watch();
        assert_eq!((w.error, w.head.as_deref()), (None, Some("a1")));
    }
}

#[test]
fn an_answer_that_does_not_parse_is_an_error_and_ends_nothing() {
    let d = dirs();
    let mut without_head_repo = open("a1");
    without_head_repo["head"]
        .as_object_mut()
        .unwrap()
        .remove("repo");
    let env = d.start();
    let space = env.space();
    for (n, pull) in [json!([]), without_head_repo].into_iter().enumerate() {
        d.pull(PULL_7, pull);
        d.at(NINE + n as u64);
        env.watch(&space, 7);
        env.poll(NINE + n as u64);
        let w = env.one_watch();
        assert_eq!(w.ended, None);
        let error = w.error.expect("an error");
        assert!(error.contains("unknown shape"), "{error}");
    }
    let log = std::fs::read_to_string(d.root.join("state/server.log")).unwrap();
    assert!(
        log.contains("o/r#7: the answer has an unknown shape"),
        "{log}"
    );
}

#[test]
fn the_watch_of_a_closed_space_is_dropped_at_the_next_sweep() {
    let d = dirs();
    let env = d.start();
    let space = env.space();
    env.watch(&space, 7);
    env.poll(NINE);
    env.client.close_space(&space).unwrap();
    env.poll(NINE + POLL);
    assert!(env.watched().is_empty());
    assert!(d.server_json().get("pr_watches").is_none());
    assert_eq!(reads(&d, PULL_7), 1);
}

#[test]
fn an_answer_for_a_watch_replaced_during_the_poll_is_dropped() {
    let d = dirs();
    d.pull(PULL_8, open("c3"));
    let env = d.start();
    let space = env.space();
    let socket = d.root.join("run").join("server.sock");
    let id = space.clone();
    d.gh.during_next_call(move || {
        let params = json!({"space_id": id, "number": 8});
        Client::new(&socket)
            .request("pr_watch.set", params)
            .unwrap();
    });
    env.watch(&space, 7);
    env.poll(NINE);
    let w = env.one_watch();
    assert_eq!((w.number, w.head), (8, None));
    env.poll(NINE);
    assert_eq!(env.one_watch().head.as_deref(), Some("c3"));
}

#[test]
fn a_watch_poll_is_the_one_github_poll_under_way() {
    let d = dirs();
    let env = d.start();
    let space = env.space();
    let (entered, inside) = mpsc::channel();
    let (release, held) = mpsc::channel::<()>();
    d.gh.during_next_call(move || {
        entered.send(()).unwrap();
        let _ = held.recv_timeout(LONG);
    });
    env.watch(&space, 7);
    env.tick(NINE);
    inside.recv_timeout(LONG).unwrap();
    assert!((env.polling)());
    env.tick(NINE + 3 * POLL);
    release.send(()).unwrap();
    env.poll(NINE + 3 * POLL);
    assert!(!(env.polling)());
    // Counted only now: a second poll would read on its own thread, later than its tick. The first
    // one ended at this time, so the watch is not due again.
    assert_eq!(reads(&d, PULL_7), 1);
}

#[test]
fn nothing_is_polled_once_the_shutdown_began() {
    let d = dirs();
    let env = d.start();
    let space = env.space();
    env.watch(&space, 7);
    env.poll(NINE);
    env.client.request("server.shutdown", json!({})).unwrap();
    env.stopped.recv_timeout(LONG).unwrap();
    env.poll(NINE + POLL);
    assert_eq!(reads(&d, PULL_7), 1);
}

#[test]
fn a_set_that_cannot_be_written_changes_nothing() {
    let d = dirs();
    d.pull(PULL_8, open("c3"));
    let env = d.start();
    let space = env.space();
    // A directory in the place of the temporary file: no save succeeds.
    let block = d.root.join("state/server.json.tmp");
    let set = |number: Option<u64>| env.refused(json!({"space_id": space, "number": number}));

    std::fs::create_dir(&block).unwrap();
    assert_eq!(set(Some(7)).0, ErrorCode::Internal);
    assert!(env.watched().is_empty());
    std::fs::remove_dir(&block).unwrap();
    env.watch(&space, 7);
    env.poll(NINE);
    let former = env.one_watch();

    std::fs::create_dir(&block).unwrap();
    assert_eq!(set(Some(8)).0, ErrorCode::Internal);
    assert_eq!(env.one_watch(), former);
    assert_eq!(set(None).0, ErrorCode::Internal);
    assert_eq!(env.one_watch(), former);
    std::fs::remove_dir(&block).unwrap();
}
