use std::io;
use std::sync::Mutex;
use std::time::Duration;

use poimen_core::github::Output;

use super::*;

const ANSWER: &str = include_str!("../fixtures/github-review-threads.json");

fn fixture() -> Value {
    serde_json::from_str(ANSWER).unwrap()
}

fn threads(answer: &Value) -> (bool, Vec<ReviewThread>) {
    match parse(answer).unwrap() {
        ThreadsResult::Ok { more, threads, .. } => (more, threads),
        ThreadsResult::None => panic!("no threads"),
    }
}

/// Records each `gh` call with its host and answers `answer`.
struct Gh {
    calls: Mutex<Vec<(String, Vec<String>)>>,
    answer: (i32, String, String),
}

impl Gh {
    fn answering(code: i32, stdout: &str, stderr: &str) -> Self {
        Gh {
            calls: Mutex::default(),
            answer: (code, stdout.to_owned(), stderr.to_owned()),
        }
    }

    fn record(&self, host: &str, args: &[String]) -> io::Result<Output> {
        let call = (host.to_owned(), args.to_vec());
        self.calls.lock().unwrap().push(call);
        let (code, stdout, stderr) = self.answer.clone();
        Ok(Output {
            code: Some(code),
            stdout,
            stderr,
        })
    }
}

impl Runner for &Gh {
    fn gh(&self, args: &[String]) -> io::Result<Output> {
        self.record("-", args)
    }
    fn gh_on(&self, host: &str, args: &[String]) -> io::Result<Output> {
        self.record(host, args)
    }
    fn now(&self) -> Duration {
        Duration::ZERO
    }
}

#[test]
fn parses_the_unresolved_threads_of_the_fixture() {
    let (more, threads) = threads(&fixture());
    assert!(!more);
    let ids: Vec<&str> = threads.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["T1", "T2", "T3", "T4", "T6"]);
    assert_eq!(
        threads[0],
        ReviewThread {
            id: "T1".into(),
            path: "lib/list.ts".into(),
            line: Some(12),
            start_line: Some(12),
            original_line: Some(12),
            side: Side::Right,
            outdated: false,
            quote: "let b = 2;".into(),
            comments: vec![
                ThreadComment {
                    author: Some("octocat".into()),
                    body: "Sort before the cut.".into(),
                    created_at: "2026-12-20T10:01:00Z".into(),
                    url: "https://github.com/o/n/pull/7#discussion_r1".into(),
                },
                ThreadComment {
                    author: None,
                    body: "Agreed.".into(),
                    created_at: "2026-12-20T10:02:00Z".into(),
                    url: "https://github.com/o/n/pull/7#discussion_r2".into(),
                },
            ],
        }
    );
    assert_eq!(
        (threads[1].start_line, threads[1].line),
        (Some(20), Some(22))
    );
    assert_eq!(
        threads[1].quote,
        "const a = 1;\nconst b = 2;\nreturn a + b;"
    );
    let old = &threads[2];
    assert_eq!(
        (old.outdated, old.line, old.original_line),
        (true, None, Some(40))
    );
    assert_eq!(threads[3].side, Side::Left);
    // The minimized comment of T6 is left out.
    assert_eq!(threads[4].comments.len(), 1);
    assert_eq!(threads[4].comments[0].body, "Still open.");
}

#[test]
fn the_quote_is_the_tail_of_the_hunk_on_the_side_of_the_thread() {
    let hunk = "@@ -1,4 +1,4 @@ fn f()\n one\n-old two\n-old three\n+new two\n+new three\n four";
    for (side, lines, expected) in [
        (Side::Right, 1, "four"),
        (Side::Right, 3, "new two\nnew three\nfour"),
        (Side::Left, 3, "old two\nold three\nfour"),
        (Side::Right, 99, "one\nnew two\nnew three\nfour"),
    ] {
        assert_eq!(quote_of(hunk, side, lines), expected, "{side:?} {lines}");
    }
    let no_newline =
        "@@ -1 +1 @@\n-a\n\\ No newline at end of file\n+b\n\\ No newline at end of file";
    assert_eq!(quote_of(no_newline, Side::Right, 2), "b");
    assert_eq!(quote_of("", Side::Right, 1), "");
}

#[test]
fn the_lines_of_the_quote_are_counted_in_the_original_commit() {
    // Thread 2 of the fixture has three lines; each change leaves fewer or none.
    let quote = |field: &str, value: Value| {
        let mut answer = fixture();
        answer["data"]["repository"]["pullRequest"]["reviewThreads"]["nodes"][1][field] = value;
        threads(&answer).1.remove(1).quote
    };
    assert_eq!(quote("startDiffSide", json!("LEFT")), "return a + b;");
    assert_eq!(quote("originalStartLine", Value::Null), "return a + b;");
    assert_eq!(
        quote("originalStartLine", json!(21)),
        "const b = 2;\nreturn a + b;"
    );
    assert_eq!(quote("originalLine", Value::Null), "");
    assert_eq!(quote("anchor", json!({ "nodes": [] })), "");
}

#[test]
fn a_path_that_is_not_in_the_repository_is_left_out() {
    for path in ["", "/etc/passwd", "C:/x", "a/../b", "..\\b", "a\nb"] {
        let mut answer = fixture();
        answer["data"]["repository"]["pullRequest"]["reviewThreads"]["nodes"][0]["path"] =
            json!(path);
        assert_eq!(threads(&answer).1[0].id, "T2", "{path:?}");
    }
}

#[test]
fn a_fork_or_a_closed_pull_request_has_no_threads() {
    for (field, value) in [
        ("isCrossRepository", json!(true)),
        ("isCrossRepository", Value::Null),
        ("state", json!("CLOSED")),
        ("state", json!("MERGED")),
    ] {
        let mut answer = fixture();
        answer["data"]["repository"]["pullRequest"][field] = value.clone();
        assert_eq!(parse(&answer), Ok(ThreadsResult::None), "{field} {value}");
    }
}

#[test]
fn a_missing_pull_request_is_the_error_of_github() {
    let answer = json!({
        "data": { "repository": { "pullRequest": null } },
        "errors": [{ "message": "Could not resolve to a PullRequest with the number of 9." }],
    });
    assert_eq!(
        parse(&answer),
        Err(GhError::Other {
            message: "Could not resolve to a PullRequest with the number of 9.".into()
        })
    );
    // `gh` itself exits with 1 for such an answer; its message is GitHub's.
    let g = Gh::answering(1, "", "gh: Could not resolve to a PullRequest.\n");
    let cache = crate::test_dir::TestDir::new("poimen-threads-cache-");
    let client = Client::new(&g, cache.to_path_buf());
    assert_eq!(
        threads_of(&client, &Repo::github_com("o", "n"), 9),
        Err(GhError::Other {
            message: "gh: Could not resolve to a PullRequest.".into()
        })
    );
}

#[test]
fn more_than_a_page_is_reported() {
    let mut answer = fixture();
    answer["data"]["repository"]["pullRequest"]["reviewThreads"]["pageInfo"]["hasNextPage"] =
        json!(true);
    assert!(threads(&answer).0);
}

#[test]
fn a_long_body_is_cut() {
    let mut answer = fixture();
    let comments = &mut answer["data"]["repository"]["pullRequest"]["reviewThreads"]["nodes"][0]["comments"]
        ["nodes"];
    // 8191 bytes, then a character of two bytes across the limit.
    comments[0]["body"] = json!(format!("{}é tail", "a".repeat(8191)));
    comments[1]["body"] = json!("b".repeat(8192));
    let first = threads(&answer).1.remove(0);
    assert_eq!(
        first.comments[0].body,
        format!("{}\n[... cut ...]", "a".repeat(8191))
    );
    assert_eq!(first.comments[1].body, "b".repeat(8192));
}

#[test]
fn the_wire_shape_is_camel_case_with_a_state_tag() {
    let mut answer = fixture();
    let nodes = &mut answer["data"]["repository"]["pullRequest"]["reviewThreads"]["nodes"];
    *nodes = json!([nodes[3].clone()]);
    assert_eq!(
        serde_json::to_string(&parse(&answer).unwrap()).unwrap(),
        r#"{"state":"ok","number":7,"prHead":"0123456789abcdef0123456789abcdef01234567","head":"","stale":true,"more":false,"threads":[{"id":"T4","path":"lib/list.ts","line":7,"startLine":null,"originalLine":7,"side":"left","outdated":false,"quote":"gone();","comments":[{"author":"octocat","body":"Why removed?","createdAt":"2026-12-20T10:05:00Z","url":"https://github.com/o/n/pull/7#discussion_r5"}]}]}"#
    );
    assert_eq!(
        serde_json::to_string(&ThreadsResult::None).unwrap(),
        r#"{"state":"none"}"#
    );
}

#[test]
fn the_call_goes_to_the_host_of_the_repository() {
    let cache = crate::test_dir::TestDir::new("poimen-threads-cache-");
    let enterprise = Repo {
        host: "ghe.example.com".into(),
        owner: "o".into(),
        name: "n".into(),
    };
    for (repo, host) in [
        (enterprise, "ghe.example.com"),
        (Repo::github_com("o", "n"), "-"),
    ] {
        let g = Gh::answering(0, ANSWER, "");
        let client = Client::new(&g, cache.to_path_buf());
        threads_of(&client, &repo, 7).unwrap();
        let calls = g.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, host);
        assert_eq!(calls[0].1[..2], ["api", "graphql"]);
        let query = calls[0].1.join(" ");
        assert!(query.contains("number state headRefOid "));
        assert!(query.contains("originalStartLine diffSide startDiffSide anchor: comments(first: 1) { nodes { diffHunk } }"));
        assert!(calls[0].1.contains(&"number=7".to_owned()));
    }
}

#[test]
fn a_second_read_within_the_cache_time_makes_no_gh_call() {
    let g = Gh::answering(0, ANSWER, "");
    let cache = crate::test_dir::TestDir::new("poimen-threads-cache-");
    let client = Client::new(&g, cache.to_path_buf());
    let repo = Repo::github_com("o", "n");
    let first = threads_of(&client, &repo, 7).unwrap();
    assert_eq!(threads_of(&client, &repo, 7).unwrap(), first);
    assert_eq!(g.calls.lock().unwrap().len(), 1);
}

#[test]
fn a_directory_without_a_github_origin_answers_none_without_a_gh_call() {
    let dir = crate::test_dir::TestDir::new("poimen-threads-");
    for args in [
        &["init", "-q", "-b", "main"][..],
        &[
            "remote",
            "add",
            "origin",
            "https://dev.azure.com/acme/p/_git/web",
        ],
    ] {
        let out = crate::test_env::command("git", &*dir)
            .arg("-C")
            .arg(&*dir)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
    }
    let g = Gh::answering(0, ANSWER, "");
    let cache = crate::test_dir::TestDir::new("poimen-threads-cache-");
    let client = Client::new(&g, cache.to_path_buf());
    assert_eq!(
        load(&client, dir.to_str().unwrap(), 7, None),
        Ok(ThreadsResult::None)
    );
    assert!(g.calls.lock().unwrap().is_empty());
}

#[test]
fn the_answer_says_whether_head_is_the_head_of_the_pull_request() {
    let dir = crate::test_dir::TestDir::new("poimen-threads-");
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.name", "t"],
        &["config", "user.email", "t@example.com"],
        &["config", "commit.gpgsign", "false"],
        &["remote", "add", "origin", "https://github.com/o/n.git"],
        &["commit", "-q", "--allow-empty", "-m", "init"],
    ] {
        let out = crate::test_env::command("git", &*dir)
            .arg("-C")
            .arg(&*dir)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
    }
    let top = dir.to_str().unwrap();
    let local = crate::git::run_bytes(top, &["rev-parse", "HEAD"]).unwrap();
    let local = String::from_utf8(local).unwrap().trim().to_owned();
    let read = |pr_head: &str| {
        let mut answer = fixture();
        answer["data"]["repository"]["pullRequest"]["headRefOid"] = json!(pr_head);
        let g = Gh::answering(0, &answer.to_string(), "");
        let cache = crate::test_dir::TestDir::new("poimen-threads-cache-");
        let client = Client::new(&g, cache.to_path_buf());
        match load(&client, top, 7, None).unwrap() {
            ThreadsResult::Ok {
                pr_head,
                head,
                stale,
                ..
            } => (pr_head, head, stale),
            ThreadsResult::None => panic!("no threads"),
        }
    };
    assert_eq!(read(&local), (local.clone(), local.clone(), false));
    let other = "f".repeat(40);
    assert_eq!(read(&other), (other.clone(), local.clone(), true));
}
