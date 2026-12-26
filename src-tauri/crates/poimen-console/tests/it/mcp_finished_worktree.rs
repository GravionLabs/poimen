//! Cleaning up after a worker (#1556, ADR 0027): workers started with `start_agent` through
//! `poimen mcp` against an in-process poimen-server, a real repository with a local `origin`,
//! and the sweeper driven with the test's clock. Every way a worktree must stay is a test of its
//! own. Unix-only.
#![cfg(unix)]

use crate::serve_answered::serve_answered;
use crate::server_dir::ServerDir;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use poimen_client::Client;
use poimen_client::protocol::{
    AgentStatus, ClientInfo, ClientKind, Event, EventsSubscribe, Terminal, TerminalCreate,
};
use poimen_console::mcp::Env;
use poimen_server::{Config, Server};
use serde_json::{Value, json};

/// The harness reports the state named on each line it reads; `idle` at the start.
const HARNESS: &str = r#""harnesses": {"worker": {"command": ["sh", "-c",
    "printf '\\033]7501;state=idle:app=w\\007'; while read l; do printf '\\033]7501;state=%s:app=w\\007' \"$l\"; done"]}}"#;

/// Worktree starts ask per call. With the rule not chosen yet a start asks for the rule first and,
/// as nobody answers that here, waits the whole `confirm_wait`.
const ASK_PER_START: &str = r#""agents": {"worktreeStarts": "ask"}"#;
const ASK_AND_KEEP: &str =
    r#""agents": {"worktreeStarts": "ask", "removeFinishedWorktrees": false}"#;

/// Past the time every worker has to be `done`.
const LATER_MS: u64 = 5 * 60_000;
const KEPT: &str = "worktree_kept";

struct Fixture {
    _guard: ServerDir,
    dir: PathBuf,
    client: Client,
    home: PathBuf,
    sweep: Box<dyn Fn(u64) + Send + Sync>,
    /// The main checkout, the space on it and the lead's terminal there.
    repo: PathBuf,
    space: String,
    lead: String,
    /// How far ahead the last sweep was.
    ahead: std::cell::Cell<u64>,
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = crate::test_env::command("git", dir)
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn commit(dir: &Path, file: &str) {
    std::fs::write(dir.join(file), file).unwrap();
    git(dir, &["add", file]);
    git(dir, &["commit", "-q", "-m", file]);
}

fn fixture(name: &str) -> Fixture {
    let guard = ServerDir::new(&format!("poimen-fin-{name}-"));
    let dir = guard.canonicalize().unwrap();
    git(&dir, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
    git(&dir, &["clone", "-q", "origin.git", "repo"]);
    let repo = dir.join("repo");
    git(&repo, &["checkout", "-q", "-b", "main"]);
    commit(&repo, "a.txt");
    git(&repo, &["push", "-q", "origin", "main"]);
    git(&repo, &["remote", "set-head", "origin", "main"]);
    let home = dir.join("home");
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: Some(home.clone()),
        pty_host: crate::server_dir::pty_host(&dir),
    };
    write_config(&home, false);
    let server = Server::bind(config.clone()).unwrap();
    let sweep = Box::new(server.finished_sweeper());
    guard.serve(server);
    let client = Client::new(&config.socket);
    let space = client
        .create_space("repo", &repo.display().to_string())
        .unwrap()
        .id;
    let lead = sleeper(&client, &space, None, None);
    Fixture {
        _guard: guard,
        dir,
        client,
        home,
        sweep,
        repo,
        space,
        lead,
        ahead: std::cell::Cell::new(LATER_MS),
    }
}

/// The user config: the harness and, with `keep`, the setting that nothing is removed.
fn write_config(home: &Path, keep: bool) {
    let path = poimen_core::settings::config_path(home);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let agents = if keep { ASK_AND_KEEP } else { ASK_PER_START };
    std::fs::write(path, format!("{{{HARNESS}, {agents}}}")).unwrap();
}

fn sleeper(client: &Client, space: &str, cwd: Option<&str>, started_by: Option<&str>) -> String {
    client
        .create_terminal(&TerminalCreate {
            space_id: space.into(),
            cwd: cwd.map(str::to_owned),
            started_by: started_by.map(str::to_owned),
            command: Some(vec!["sh".into(), "-c".into(), "sleep 600".into()]),
            ..Default::default()
        })
        .unwrap()
        .id
}

fn wait_until(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::yield_now();
    }
}

/// Calls an MCP tool as the lead; the app allows whatever is asked.
fn call(f: &Fixture, tool: &str, args: Value) -> Value {
    let events = f
        .client
        .subscribe_with(EventsSubscribe {
            client: Some(ClientInfo {
                kind: ClientKind::App,
                pid: std::process::id(),
            }),
            confirms: true,
            ..Default::default()
        })
        .unwrap();
    let client = f.client.clone();
    let (stop, stopped) = mpsc::channel::<()>();
    thread::spawn(move || {
        for event in events.flatten() {
            if stopped.try_recv().is_ok() {
                return;
            }
            if let Event::AgentConfirmRequested { id, .. } = event {
                client.answer_agent_confirm(&id, true).unwrap();
            }
        }
    });
    let env = Env {
        terminal_id: Some(&f.lead),
        home: Some(f.home.clone()),
        confirm_wait: Duration::from_secs(10),
        events_dir: None,
    };
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": tool, "arguments": args}});
    let mut out = Vec::new();
    serve_answered(&f.client, &env, format!("{msg}\n"), &mut out);
    drop(stop);
    let line = String::from_utf8(out).unwrap();
    serde_json::from_str::<Value>(line.lines().next().unwrap()).unwrap()["result"].clone()
}

/// A started worker: its terminal, space and worktree.
struct Worker {
    terminal: String,
    space: String,
    path: PathBuf,
}

fn start_with(f: &Fixture, branch: &str, new_space: bool) -> Worker {
    let r = call(
        f,
        "start_agent",
        json!({"harness": "worker", "name": branch, "worktree": {"branch": branch},
               "new_space": new_space}),
    );
    let v = &r["structuredContent"];
    let text = |p: &str| {
        v.pointer(p)
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("{p} in {r}"))
            .to_owned()
    };
    Worker {
        terminal: text("/terminal"),
        space: text("/space"),
        path: PathBuf::from(text("/worktree/path")),
    }
}

fn start(f: &Fixture, branch: &str) -> Worker {
    start_with(f, branch, false)
}

fn find(f: &Fixture, id: &str) -> Option<Terminal> {
    let all = f.client.list_terminals(None).unwrap();
    all.into_iter().find(|t| t.id == id)
}

/// Makes the worker's agent report `state` and waits until the server has it.
fn report(f: &Fixture, worker: &Worker, state: &str, status: AgentStatus) {
    f.client
        .input(&worker.terminal, &format!("{state}\n"))
        .unwrap();
    wait_until(state, || {
        find(f, &worker.terminal)
            .and_then(|t| t.agent)
            .is_some_and(|a| a.status == status)
    });
}

fn done(f: &Fixture, worker: &Worker) {
    report(f, worker, "done", AgentStatus::Done);
}

fn now_ms() -> u64 {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

/// A sweep well after the workers were done, later than every one before it.
fn sweep(f: &Fixture) {
    f.ahead.set(f.ahead.get() + LATER_MS);
    (f.sweep)(now_ms() + f.ahead.get());
}

/// The worker commits and pushes; the pull request is then merged and the branch deleted.
fn push_work(worker: &Worker, branch: &str) {
    commit(&worker.path, "work.txt");
    git(&worker.path, &["push", "-q", "origin", branch]);
}

fn merge_and_delete(f: &Fixture, branch: &str) {
    // A squash merge: the commits of the branch are in no remote branch afterwards.
    git(
        &f.repo,
        &["merge", "-q", "--squash", &format!("origin/{branch}")],
    );
    git(&f.repo, &["commit", "-q", "-m", "squash"]);
    git(&f.repo, &["push", "-q", "origin", "main"]);
    git(&f.repo, &["push", "-q", "origin", "--delete", branch]);
}

fn has_branch(f: &Fixture, branch: &str) -> bool {
    !git(&f.repo, &["branch", "--list", branch]).is_empty()
}

fn assert_kept(f: &Fixture, worker: &Worker, why: &str) {
    assert!(worker.path.is_dir(), "the worktree stays");
    let terminal = find(f, &worker.terminal).expect("the terminal stays");
    let reason = terminal.tokens.get(KEPT).cloned().unwrap_or_default();
    assert!(reason.contains(why), "reason {reason:?}, wanted {why:?}");
}

fn assert_removed(f: &Fixture, worker: &Worker) {
    assert!(!worker.path.exists(), "the worktree is removed");
    assert!(
        find(f, &worker.terminal).is_none(),
        "the terminal is closed"
    );
}

#[test]
fn a_merged_worker_worktree_is_removed_with_its_tab_and_branch() {
    let f = fixture("merged");
    let w = start(&f, "feat/a");
    push_work(&w, "feat/a");
    done(&f, &w);
    sweep(&f);
    assert_kept(&f, &w, "not merged into");
    merge_and_delete(&f, "feat/a");
    sweep(&f);
    assert_removed(&f, &w);
    assert!(!has_branch(&f, "feat/a"));
    let layout = f.client.list_layout().unwrap();
    assert!(
        !serde_json::to_string(&layout.tabs)
            .unwrap()
            .contains(&format!("\"{}\"", w.terminal)),
        "its tab is gone"
    );
    assert!(find(&f, &f.lead).is_some(), "the lead stays");
    let r = call(
        &f,
        "wait_any",
        json!({"terminals": [w.terminal], "timeout_s": 5}),
    );
    assert_eq!(r["structuredContent"]["fired"]["status"], "gone", "{r}");
}

/// The pull request is squash-merged into `base`; the branch stays on `origin`.
fn squash_and_keep(f: &Fixture, branch: &str, base: &str) {
    git(&f.repo, &["checkout", "-q", "-B", "merge", "origin/main"]);
    git(
        &f.repo,
        &["merge", "-q", "--squash", &format!("origin/{branch}")],
    );
    git(&f.repo, &["commit", "-q", "-m", "squash"]);
    // Later work on the base, after the squash merge.
    commit(&f.repo, "later.txt");
    git(&f.repo, &["push", "-q", "origin", &format!("merge:{base}")]);
    git(&f.repo, &["checkout", "-q", "main"]);
}

#[test]
fn a_squash_merged_worker_worktree_is_removed_while_its_branch_is_still_on_origin() {
    for base in ["release/next", "main"] {
        let f = fixture("squashed");
        let w = start(&f, "feat/a");
        push_work(&w, "feat/a");
        done(&f, &w);
        sweep(&f);
        assert_kept(&f, &w, "branch not merged into release/next or main");
        squash_and_keep(&f, "feat/a", base);
        sweep(&f);
        assert_removed(&f, &w);
        assert!(!has_branch(&f, "feat/a"));
        assert!(
            !git(&f.repo, &["ls-remote", "--heads", "origin", "feat/a"]).is_empty(),
            "the remote branch is never deleted"
        );
    }
}

#[test]
fn a_branch_with_more_work_after_its_squash_merge_keeps_it() {
    let f = fixture("more-work");
    let w = start(&f, "feat/a");
    push_work(&w, "feat/a");
    done(&f, &w);
    squash_and_keep(&f, "feat/a", "release/next");
    commit(&w.path, "more.txt");
    git(&w.path, &["push", "-q", "origin", "feat/a"]);
    sweep(&f);
    assert_kept(&f, &w, "branch not merged into release/next or main");
    assert!(has_branch(&f, "feat/a"));
}

#[test]
fn a_squash_merged_worktree_with_uncommitted_changes_stays() {
    let f = fixture("squash-dirty");
    let w = start(&f, "feat/a");
    push_work(&w, "feat/a");
    done(&f, &w);
    squash_and_keep(&f, "feat/a", "release/next");
    std::fs::write(w.path.join("note.txt"), "n").unwrap();
    sweep(&f);
    assert_kept(&f, &w, "uncommitted");
}

#[test]
fn nothing_is_removed_right_after_the_agent_is_done() {
    let f = fixture("grace");
    let w = start(&f, "feat/a");
    git(&w.path, &["checkout", "-q", "--detach"]);
    done(&f, &w);
    (f.sweep)(now_ms());
    assert!(w.path.is_dir());
    assert!(!find(&f, &w.terminal).unwrap().tokens.contains_key(KEPT));
}

#[test]
fn a_report_the_busy_starter_was_not_told_of_keeps_it() {
    let f = fixture("report");
    let w = start(&f, "review-1");
    git(&w.path, &["checkout", "-q", "--detach"]);
    let tell = |seq: u64, status: &str| {
        f.client
            .request(
                "terminal.report_agent",
                json!({"terminal_id": f.lead, "seq": seq, "status": status}),
            )
            .unwrap();
    };
    tell(1, "working");
    f.client
        .request(
            "terminal.report_done",
            json!({"terminal_id": w.terminal, "outcome": "succeeded", "summary": "ok"}),
        )
        .unwrap();
    done(&f, &w);
    sweep(&f);
    assert!(w.path.is_dir());
    tell(2, "done");
    wait_until("the starter is told", || {
        find(&f, &w.terminal)
            .and_then(|t| t.report)
            .is_some_and(|r| r.notified)
    });
    sweep(&f);
    assert_removed(&f, &w);
}

#[test]
fn a_detached_worktree_is_removed_when_its_agent_is_done() {
    let f = fixture("detached");
    let w = start_with(&f, "review-1", true);
    git(&w.path, &["checkout", "-q", "--detach"]);
    report(&f, &w, "working", AgentStatus::Working);
    sweep(&f);
    assert!(w.path.is_dir(), "its agent works");
    done(&f, &w);
    sweep(&f);
    assert_removed(&f, &w);
    assert!(!has_branch(&f, "review-1"));
    let spaces = f.client.list_spaces().unwrap();
    assert!(
        spaces.iter().all(|s| s.id != w.space),
        "the space made for it is closed"
    );
    assert!(spaces.iter().any(|s| s.id == f.space));
}

#[test]
fn a_worktree_started_at_a_ref_is_removed_like_one_with_a_branch() {
    let f = fixture("at-ref");
    let r = call(
        &f,
        "start_agent",
        json!({"harness": "worker", "name": "review", "worktree": {"ref": "HEAD"},
               "new_space": true}),
    );
    let v = &r["structuredContent"];
    assert!(v["worktree"]["branch"].is_null(), "{r}");
    let w = Worker {
        terminal: v["terminal"].as_str().unwrap().to_owned(),
        space: v["space"].as_str().unwrap().to_owned(),
        path: PathBuf::from(v["worktree"]["path"].as_str().unwrap()),
    };
    assert_eq!(
        git(&w.path, &["rev-parse", "HEAD"]),
        git(&f.repo, &["rev-parse", "HEAD"])
    );
    report(&f, &w, "working", AgentStatus::Working);
    done(&f, &w);
    sweep(&f);
    assert_removed(&f, &w);
}

#[test]
fn a_ref_unknown_even_to_origin_is_refused_by_name_and_makes_no_worktree() {
    let f = fixture("unknown-ref");
    let before = git(&f.repo, &["worktree", "list"]);
    let r = call(
        &f,
        "start_agent",
        json!({"harness": "worker", "name": "review",
               "worktree": {"ref": "refs/pull/99/head"}}),
    );
    assert_eq!(r["isError"], true, "{r}");
    assert!(r.to_string().contains("refs/pull/99/head"), "{r}");
    assert_eq!(git(&f.repo, &["worktree", "list"]), before);
}

#[test]
fn a_worker_the_lead_closed_after_it_was_done_still_counts() {
    let f = fixture("closed");
    let w = start(&f, "review-1");
    git(&w.path, &["checkout", "-q", "--detach"]);
    done(&f, &w);
    f.client.close_terminal(&w.terminal).unwrap();
    sweep(&f);
    assert!(!w.path.exists());
}

#[test]
fn a_worker_closed_while_it_worked_keeps_the_worktree() {
    let f = fixture("forced");
    let w = start(&f, "review-1");
    git(&w.path, &["checkout", "-q", "--detach"]);
    done(&f, &w);
    report(&f, &w, "working", AgentStatus::Working);
    f.client.close_terminal(&w.terminal).unwrap();
    sweep(&f);
    assert!(w.path.is_dir());
}

#[test]
fn uncommitted_changes_keep_it_with_the_reason() {
    let f = fixture("dirty");
    let w = start(&f, "review-1");
    git(&w.path, &["checkout", "-q", "--detach"]);
    std::fs::write(w.path.join("note.txt"), "n").unwrap();
    done(&f, &w);
    sweep(&f);
    assert_kept(&f, &w, "uncommitted");
    std::fs::remove_file(w.path.join("note.txt")).unwrap();
    sweep(&f);
    assert_removed(&f, &w);
}

#[test]
fn unpushed_commits_keep_it_with_the_reason() {
    let f = fixture("unpushed");
    let w = start(&f, "feat/a");
    push_work(&w, "feat/a");
    commit(&w.path, "more.txt");
    done(&f, &w);
    sweep(&f);
    assert_kept(&f, &w, "no remote branch");
    merge_and_delete(&f, "feat/a");
    sweep(&f);
    assert_kept(&f, &w, "no remote branch");
    assert!(has_branch(&f, "feat/a"));
}

#[test]
fn a_worktree_start_agent_did_not_create_is_never_touched() {
    let f = fixture("reused");
    let own = f.dir.join("mine");
    git(
        &f.repo,
        &["worktree", "add", "-q", "-b", "mine", own.to_str().unwrap()],
    );
    let w = start(&f, "mine");
    assert_eq!(w.path, own);
    git(&own, &["checkout", "-q", "--detach"]);
    done(&f, &w);
    sweep(&f);
    assert!(own.is_dir());
    let terminal = find(&f, &w.terminal).expect("its terminal stays");
    assert!(!terminal.tokens.contains_key(KEPT));
}

#[test]
fn with_the_setting_off_nothing_is_removed() {
    let f = fixture("off");
    write_config(&f.home, true);
    let w = start(&f, "review-1");
    git(&w.path, &["checkout", "-q", "--detach"]);
    done(&f, &w);
    sweep(&f);
    assert!(w.path.is_dir());
    assert!(find(&f, &w.terminal).is_some());
    write_config(&f.home, false);
    sweep(&f);
    assert_removed(&f, &w);
}

#[test]
fn another_worker_that_still_works_keeps_it() {
    let f = fixture("second");
    let first = start(&f, "review-1");
    let second = start(&f, "review-1");
    assert_eq!(first.path, second.path);
    git(&first.path, &["checkout", "-q", "--detach"]);
    done(&f, &first);
    report(&f, &second, "working", AgentStatus::Working);
    sweep(&f);
    assert_kept(&f, &first, "still works");
    done(&f, &second);
    sweep(&f);
    assert_removed(&f, &first);
    assert!(find(&f, &second.terminal).is_none());
}

#[test]
fn a_terminal_the_user_opened_in_it_keeps_it_for_good() {
    let f = fixture("user");
    let w = start(&f, "review-1");
    git(&w.path, &["checkout", "-q", "--detach"]);
    let mine = sleeper(&f.client, &f.space, w.path.to_str(), None);
    done(&f, &w);
    sweep(&f);
    assert_kept(&f, &w, "you opened");
    f.client.close_terminal(&mine).unwrap();
    sweep(&f);
    assert_kept(&f, &w, "you opened");
}

#[test]
fn a_shell_an_agent_started_in_it_keeps_it_while_it_is_open() {
    let f = fixture("shell");
    let w = start(&f, "review-1");
    git(&w.path, &["checkout", "-q", "--detach"]);
    let shell = sleeper(&f.client, &f.space, w.path.to_str(), Some(&w.terminal));
    done(&f, &w);
    sweep(&f);
    assert_kept(&f, &w, "not its worker's");
    f.client.close_terminal(&shell).unwrap();
    sweep(&f);
    assert_removed(&f, &w);
}

#[test]
fn input_after_the_agent_was_done_keeps_it() {
    let f = fixture("typed");
    let w = start(&f, "review-1");
    git(&w.path, &["checkout", "-q", "--detach"]);
    done(&f, &w);
    // A focus report of an attached view is not typing.
    f.client.input(&w.terminal, "\u{1b}[I").unwrap();
    (f.sweep)(now_ms());
    let done_by = now_ms();
    wait_until("a later millisecond", || now_ms() > done_by);
    f.client.input(&w.terminal, "x").unwrap();
    sweep(&f);
    assert_kept(&f, &w, "got input");
}

#[test]
fn a_new_space_the_user_added_on_it_keeps_it() {
    let f = fixture("space");
    let w = start(&f, "review-1");
    git(&w.path, &["checkout", "-q", "--detach"]);
    let mine = f
        .client
        .create_space("look", w.path.to_str().unwrap())
        .unwrap();
    done(&f, &w);
    sweep(&f);
    assert_kept(&f, &w, "a space is open");
    f.client.close_space(&mine.id).unwrap();
    sweep(&f);
    assert_removed(&f, &w);
}

/// Records that a sandboxed agent wrote the worktree of `worker`.
fn sandboxed(f: &Fixture, worker: &Worker) {
    let common = f.repo.join(".git");
    let roots = poimen_core::sandbox_roots::Roots {
        write: vec![worker.path.clone(), common.clone()],
        common: vec![common],
    };
    let settings = f.dir.join("state/sandbox");
    poimen_core::sandbox_roots::record(&settings, &worker.path, roots, Vec::new()).unwrap();
}

#[test]
fn the_merged_worktree_of_a_sandboxed_worker_is_removed_too() {
    let f = fixture("boxed");
    let w = start(&f, "feat/a");
    sandboxed(&f, &w);
    push_work(&w, "feat/a");
    // Remembers that the branch was pushed.
    sweep(&f);
    merge_and_delete(&f, "feat/a");
    done(&f, &w);
    sweep(&f);
    assert_removed(&f, &w);
}

#[test]
fn a_sandboxed_workers_worktree_with_a_teardown_stays_for_the_user() {
    let f = fixture("boxed-down");
    let ran = f.dir.join("ran");
    let project = json!({ "teardown": format!("touch '{}'", ran.display()) }).to_string();
    std::fs::create_dir_all(f.repo.join(".poimen")).unwrap();
    std::fs::write(f.repo.join(".poimen/config.json"), &project).unwrap();
    let hash = poimen_core::trust::sha256_hex(&project);
    let trusted = json!({ f.repo.display().to_string(): hash });
    let config = format!("{{{HARNESS}, {ASK_PER_START}, \"trustedProjects\": {trusted}}}");
    std::fs::write(poimen_core::settings::config_path(&f.home), config).unwrap();
    let w = start(&f, "feat/a");
    sandboxed(&f, &w);
    push_work(&w, "feat/a");
    sweep(&f);
    merge_and_delete(&f, "feat/a");
    done(&f, &w);
    sweep(&f);
    assert_kept(&f, &w, "its teardown did not run");
    assert!(!ran.exists());
}
