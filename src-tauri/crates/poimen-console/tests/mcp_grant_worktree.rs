//! Worktree starts under a scoped write grant (#1452, ADR 0018 amendment #1448) through `poimen
//! mcp` against an in-process poimen-server, with a stand-in for the app. Every way a grant must
//! not cover a worktree start is a test of its own. Unix-only.
#![cfg(unix)]

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::protocol::{
    AgentGrantAddWorktreeSpace, AgentGrantAnswer, AgentWriteAction, ClientInfo, ClientKind, Event,
    EventsSubscribe, TerminalCreate,
};
use poimen_console::mcp::{self, Env};
use poimen_server::{Config, PtyHost, Server};
use serde_json::{Value, json};

struct Fixture {
    /// Ends the server and removes the directory.
    _guard: ServerDir,
    dir: PathBuf,
    client: Client,
    home: PathBuf,
    /// The lead's own space (no repository) and its terminal.
    own: String,
    lead: String,
    /// The main checkout of `repo` (branches `w1`..`w4`, `x`) and of another repository.
    repo: String,
    other: String,
}

fn git(dir: &Path, args: &[&str]) {
    let ok = poimen_core::gui_path::command("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

/// The harness `worker` reports itself idle (OSC 7501), and working once a prompt was typed.
const HARNESS: &str = r#"{"harnesses": {"worker": {"command": ["sh", "-c",
    "printf '\\033]7501;state=idle:app=w\\007'; read l; printf '\\033]7501;state=working:app=w\\007'; sleep 60"]}}}"#;

fn fixture(name: &str) -> Fixture {
    let guard = ServerDir::new(&format!("poimen-mcpgw-{name}-"));
    for d in ["work", "repo", "other"] {
        std::fs::create_dir_all(guard.join(d)).unwrap();
    }
    let dir = guard.canonicalize().unwrap();
    for repo in ["repo", "other"] {
        let repo = dir.join(repo);
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "init"]);
    }
    for b in ["w1", "w2", "w3", "w4", "x"] {
        git(&dir.join("repo"), &["branch", b]);
    }
    let home = dir.join("home");
    let config = poimen_core::settings::config_path(&home);
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(config, HARNESS).unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: None,
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    let server = Server::bind(config.clone()).unwrap();
    guard.serve(server);
    let client = Client::new(&config.socket);
    let space = |name: &str| space_on(&client, &dir.join(name));
    let (own, repo, other) = (space("work"), space("repo"), space("other"));
    let lead = sleeper(&client, &own, "lead");
    Fixture {
        _guard: guard,
        dir,
        client,
        home,
        own,
        lead,
        repo,
        other,
    }
}

fn space_on(client: &Client, dir: &Path) -> String {
    let name = dir.file_name().unwrap().to_string_lossy();
    client
        .create_space(&name, &dir.display().to_string())
        .unwrap()
        .id
}

fn sleeper(client: &Client, space: &str, name: &str) -> String {
    client
        .create_terminal(&TerminalCreate {
            space_id: space.into(),
            name: Some(name.into()),
            command: Some(vec!["sh".into(), "-c".into(), "sleep 60".into()]),
            ..Default::default()
        })
        .unwrap()
        .id
}

fn app(client: &Client) -> Receiver<Event> {
    let stream = client
        .subscribe_with(EventsSubscribe {
            client: Some(ClientInfo {
                kind: ClientKind::App,
                pid: std::process::id(),
            }),
            confirms: true,
            ..Default::default()
        })
        .unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for event in stream.flatten() {
            if tx.send(event).is_err() {
                return;
            }
        }
    });
    rx
}

/// A question would wait this long: a covered write that asks fails instead of passing.
const ASK_WAIT: Duration = Duration::from_secs(3);

fn call(f: &Fixture, terminal: &str, tool: &str, args: Value) -> Value {
    let env = Env {
        terminal_id: Some(terminal),
        home: Some(f.home.clone()),
        confirm_wait: ASK_WAIT,
        events_dir: None,
    };
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": tool, "arguments": args}});
    let mut out = Vec::new();
    mcp::serve_with(&f.client, &env, Cursor::new(format!("{msg}\n")), &mut out).unwrap();
    let line = String::from_utf8(out).unwrap();
    serde_json::from_str::<Value>(line.lines().next().unwrap()).unwrap()["result"].clone()
}

fn text(result: &Value) -> String {
    result["content"][0]["text"]
        .as_str()
        .unwrap_or("")
        .to_owned()
}

fn yes() -> AgentGrantAnswer {
    AgentGrantAnswer {
        id: String::new(),
        approve: true,
        spaces: None,
        max_agents: None,
        worktrees: None,
    }
}

/// The lead's grant over `spaces`, confirmed in the app with `answer`; the grant id and an app
/// that sees what happens afterwards.
fn grant_with(
    f: &Fixture,
    spaces: &[&str],
    tools: &[&str],
    worktrees: bool,
    answer: AgentGrantAnswer,
) -> (String, Receiver<Event>) {
    let rx = app(&f.client);
    let seen = app(&f.client);
    let client = f.client.clone();
    let asked = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if let Event::AgentGrantRequested { id, .. } = rx.recv_timeout(left).unwrap() {
                client
                    .answer_agent_grant(&AgentGrantAnswer { id, ..answer })
                    .unwrap();
                return;
            }
        }
    });
    let r = call(
        f,
        &f.lead,
        "request_grant",
        json!({"plan": "workers", "spaces": spaces, "tools": tools, "max_agents": 3,
               "worktrees": worktrees}),
    );
    asked.join().unwrap();
    assert_eq!(r["structuredContent"]["granted"], true, "{r}");
    let id = r["structuredContent"]["grant"]["id"].as_str().unwrap();
    (id.to_owned(), seen)
}

fn grant(
    f: &Fixture,
    spaces: &[&str],
    tools: &[&str],
    worktrees: bool,
) -> (String, Receiver<Event>) {
    grant_with(f, spaces, tools, worktrees, yes())
}

const ALL: &[&str] = &["start_agent", "prompt_agent", "stop_terminal"];

/// A worker on `branch` in a new space on its worktree (`new_space`).
fn start_in_worktree(f: &Fixture, from: &str, space: &str, branch: &str) -> Value {
    call(
        f,
        from,
        "start_agent",
        json!({"space": space, "harness": "worker", "name": branch,
               "worktree": {"branch": branch}, "new_space": true}),
    )
}

/// A worker on `branch` in `space` itself, the default placement (#1515).
fn start_in_place(f: &Fixture, from: &str, space: &str, branch: &str, name: &str) -> Value {
    call(
        f,
        from,
        "start_agent",
        json!({"space": space, "harness": "worker", "name": name,
               "worktree": {"branch": branch}}),
    )
}

fn terminal_of(f: &Fixture, id: &str) -> poimen_client::protocol::Terminal {
    let all = f.client.list_terminals(None).unwrap();
    all.into_iter().find(|t| t.id == id).expect("the terminal")
}

/// The tab of `space` that holds `terminal`.
fn tab_of(f: &Fixture, space: &str, terminal: &str) -> String {
    let layout = f.client.list_layout().unwrap();
    let tab = layout
        .tabs
        .iter()
        .find(|t| t.space_id == space && serde_json::to_string(&t.root).unwrap().contains(terminal))
        .expect("a tab with the terminal");
    tab.tab_id.clone()
}

#[test]
fn worktree_workers_open_in_the_leads_space_one_tab_per_worktree() {
    let f = fixture("in-place");
    let (_, seen) = grant(&f, &[&f.repo], ALL, true);
    let before = space_count(&f);
    let implement = start_in_place(&f, &f.lead, &f.repo, "w1", "#1 implement");
    assert_eq!(implement["isError"], Value::Null, "{implement}");
    assert_eq!(implement["structuredContent"]["space"], f.repo.as_str());
    let path = implement["structuredContent"]["worktree"]["path"]
        .as_str()
        .unwrap()
        .to_owned();
    let first = implement["structuredContent"]["terminal"].as_str().unwrap();
    assert_eq!(
        std::fs::canonicalize(terminal_of(&f, first).cwd).unwrap(),
        std::fs::canonicalize(&path).unwrap()
    );
    assert_eq!(
        next_write(&seen),
        (AgentWriteAction::StartAgent, f.repo.clone(), false)
    );

    // A second worker of the same worktree reuses it without a question and splits the first
    // one's tab (#1549).
    let review = start_in_place(&f, &f.lead, &f.repo, "w1", "#1 review");
    assert_eq!(review["isError"], Value::Null, "{review}");
    assert_eq!(review["structuredContent"]["worktree"]["created"], false);
    let second = review["structuredContent"]["terminal"].as_str().unwrap();
    assert_eq!(tab_of(&f, &f.repo, first), tab_of(&f, &f.repo, second));
    assert_eq!(
        terminal_of(&f, second).started_by.as_deref(),
        Some(f.lead.as_str())
    );

    // Another worktree gets a tab of its own.
    let other = start_in_place(&f, &f.lead, &f.repo, "w2", "#2 implement");
    assert_eq!(other["isError"], Value::Null, "{other}");
    let third = other["structuredContent"]["terminal"].as_str().unwrap();
    assert_ne!(tab_of(&f, &f.repo, first), tab_of(&f, &f.repo, third));

    assert_eq!(space_count(&f), before, "no space was made");
    assert_eq!(granted_spaces(&f), std::slice::from_ref(&f.repo));
    no_question(&seen);
}

#[test]
fn new_space_is_refused_without_a_worktree_and_when_not_a_boolean() {
    let f = fixture("new-space-args");
    let r = call(
        &f,
        &f.lead,
        "start_agent",
        json!({"space": f.repo, "harness": "worker", "new_space": true}),
    );
    assert_eq!(r["isError"], true, "{r}");
    assert!(text(&r).contains("needs `worktree`"), "{}", text(&r));
    let r = call(
        &f,
        &f.lead,
        "start_agent",
        json!({"space": f.repo, "harness": "worker", "worktree": {"branch": "w1"},
               "new_space": "yes"}),
    );
    assert_eq!(r["isError"], true, "{r}");
    assert!(text(&r).contains("true or false"), "{}", text(&r));
}

/// The next `agent.wrote` the app sees; a question before it fails the test.
fn next_write(seen: &Receiver<Event>) -> (AgentWriteAction, String, bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match seen.recv_timeout(left).expect("agent.wrote") {
            e @ Event::AgentConfirmRequested { .. } => panic!("a question was asked: {e:?}"),
            Event::AgentWrote {
                action,
                space_id,
                confirmed,
                ..
            } => return (action, space_id, confirmed),
            _ => {}
        }
    }
}

fn no_question(seen: &Receiver<Event>) {
    while let Ok(e) = seen.try_recv() {
        assert!(!matches!(e, Event::AgentConfirmRequested { .. }), "{e:?}");
    }
}

/// The app's answer `approve` to the next question, which must be a `start_agent`.
fn answer_start(f: &Fixture, approve: bool) -> thread::JoinHandle<String> {
    let rx = app(&f.client);
    let client = f.client.clone();
    thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if let Event::AgentConfirmRequested {
                id, action, text, ..
            } = rx.recv_timeout(left).expect("a question")
            {
                assert_eq!(action, AgentWriteAction::StartAgent);
                client.answer_agent_confirm(&id, approve).unwrap();
                return text;
            }
        }
    })
}

fn granted_spaces(f: &Fixture) -> Vec<String> {
    let grants = f.client.agent_grants().unwrap().grants;
    grants
        .first()
        .map(|g| g.spaces.iter().map(|s| s.id.clone()).collect())
        .unwrap_or_default()
}

fn space_count(f: &Fixture) -> usize {
    f.client.list_spaces().unwrap().len()
}

#[test]
fn three_worktree_workers_start_without_a_dialog_and_their_spaces_join_the_grant() {
    let f = fixture("three");
    let (_, seen) = grant(&f, &[&f.repo], ALL, true);
    let mut workers = Vec::new();
    for branch in ["w1", "w2", "w3"] {
        let r = start_in_worktree(&f, &f.lead, &f.repo, branch);
        assert_eq!(r["isError"], Value::Null, "{r}");
        let space = r["structuredContent"]["space"].as_str().unwrap().to_owned();
        assert_ne!(space, f.repo);
        assert_eq!(r["structuredContent"]["worktree"]["branch"], branch, "{r}");
        assert_eq!(
            next_write(&seen),
            (AgentWriteAction::StartAgent, space.clone(), false),
            "announced, unconfirmed"
        );
        let terminal = r["structuredContent"]["terminal"].as_str().unwrap();
        workers.push((terminal.to_owned(), space));
    }
    let spaces = granted_spaces(&f);
    assert_eq!(spaces.len(), 4, "{spaces:?}");
    assert!(
        workers.iter().all(|(_, s)| spaces.contains(s)),
        "{spaces:?}"
    );

    // A fourth is over `max_agents`: refused with the reason, nothing asked, nothing made.
    let before = space_count(&f);
    let r = start_in_worktree(&f, &f.lead, &f.repo, "w4");
    assert_eq!(r["isError"], true, "{r}");
    assert!(text(&r).contains("allows 3 agents"), "{}", text(&r));
    assert_eq!(space_count(&f), before);
    no_question(&seen);

    // The workers' spaces are in the grant: prompting and stopping them asks nothing.
    let (terminal, space) = &workers[0];
    let r = call(
        &f,
        &f.lead,
        "prompt_agent",
        json!({"terminal": terminal, "text": "go"}),
    );
    assert_eq!(r["structuredContent"]["sent"], true, "{r}");
    assert_eq!(
        next_write(&seen),
        (AgentWriteAction::PromptAgent, space.clone(), false)
    );
    let r = call(
        &f,
        &f.lead,
        "stop_terminal",
        json!({"terminal": terminal, "mode": "close", "force": true}),
    );
    assert_eq!(r["isError"], Value::Null, "{r}");
    assert_eq!(
        next_write(&seen),
        (AgentWriteAction::StopTerminal, space.clone(), false)
    );
}

/// The start asks, the user says no: refused, and no space is made.
fn asks(f: &Fixture, from: &str, space: &str) {
    let before = space_count(f);
    let asked = answer_start(f, false);
    let r = start_in_worktree(f, from, space, "x");
    asked.join().unwrap();
    assert_eq!(r["isError"], true, "{r}");
    assert!(text(&r).contains("declined"), "{}", text(&r));
    assert_eq!(space_count(f), before);
}

/// The user's own linked worktree of `repo` on branch `x`, with a space on it when `open`.
fn users_worktree(f: &Fixture, open: bool) -> PathBuf {
    let path = f.dir.join("repo-user");
    git(
        &f.dir.join("repo"),
        &["worktree", "add", "-q", path.to_str().unwrap(), "x"],
    );
    if open {
        space_on(&f.client, &path);
    }
    path
}

#[test]
fn a_covered_start_that_reuses_the_users_worktree_asks_and_its_space_joins_no_grant() {
    let f = fixture("reuse-users");
    let (_, seen) = grant(&f, &[&f.repo], ALL, true);
    users_worktree(&f, true);
    asks(&f, &f.lead, &f.repo);
    // A yes runs it, as an uncovered start: confirmed, and the space is in no grant.
    let asked = answer_start(&f, true);
    let r = start_in_worktree(&f, &f.lead, &f.repo, "x");
    let question = asked.join().unwrap();
    assert!(
        question.contains("reuses the existing worktree"),
        "{question}"
    );
    assert_eq!(r["isError"], Value::Null, "{r}");
    assert_eq!(r["structuredContent"]["worktree"]["created"], false, "{r}");
    let space = r["structuredContent"]["space"].as_str().unwrap();
    assert!(!granted_spaces(&f).iter().any(|s| s == space));
    let wrote = loop {
        let e = seen.recv_timeout(Duration::from_secs(10));
        if let Event::AgentWrote { confirmed, .. } = e.expect("agent.wrote") {
            break confirmed;
        }
    };
    assert!(wrote, "announced as confirmed");
}

#[test]
fn a_covered_start_that_reuses_a_worktree_without_a_space_asks() {
    let f = fixture("reuse-closed");
    grant(&f, &[&f.repo], ALL, true);
    users_worktree(&f, false);
    asks(&f, &f.lead, &f.repo);
}

#[test]
fn the_lead_starting_again_in_its_own_workers_worktree_needs_no_dialog() {
    let f = fixture("reuse-own");
    let (_, seen) = grant(&f, &[&f.repo], ALL, true);
    let first = start_in_worktree(&f, &f.lead, &f.repo, "w1");
    assert_eq!(first["isError"], Value::Null, "{first}");
    let again = start_in_worktree(&f, &f.lead, &f.repo, "w1");
    assert_eq!(again["isError"], Value::Null, "{again}");
    assert_eq!(again["structuredContent"]["worktree"]["created"], false);
    let space = again["structuredContent"]["space"].as_str().unwrap();
    assert!(granted_spaces(&f).iter().any(|s| s == space));
    no_question(&seen);
}

#[test]
fn a_grant_without_worktrees_does_not_cover_a_worktree_start() {
    let f = fixture("no-worktrees");
    grant(&f, &[&f.repo], ALL, false);
    asks(&f, &f.lead, &f.repo);
}

#[test]
fn a_worktree_line_the_user_unchecked_does_not_cover_a_worktree_start() {
    let f = fixture("unchecked");
    let off = AgentGrantAnswer {
        worktrees: Some(false),
        ..yes()
    };
    grant_with(&f, &[&f.repo], ALL, true, off);
    asks(&f, &f.lead, &f.repo);
}

#[test]
fn a_worktree_start_from_a_space_outside_the_grant_asks_also_in_the_own_space() {
    let f = fixture("outside");
    grant(&f, &[&f.repo], ALL, true);
    asks(&f, &f.lead, &f.other);
    asks(&f, &f.lead, &f.own);
}

#[test]
fn a_worktree_grant_without_start_agent_does_not_cover_a_worktree_start() {
    let f = fixture("no-start");
    grant(&f, &[&f.repo], &["prompt_agent"], true);
    asks(&f, &f.lead, &f.repo);
}

#[test]
fn another_terminal_cannot_use_the_worktree_grant() {
    let f = fixture("other-terminal");
    grant(&f, &[&f.repo], ALL, true);
    let other = sleeper(&f.client, &f.own, "other");
    asks(&f, &other, &f.repo);
}

#[test]
fn a_failed_join_closes_the_new_space_and_fails_the_start() {
    let f = fixture("join-fails");
    grant(&f, &[&f.repo], ALL, true);
    let (before, terminals) = (
        space_count(&f),
        f.client.list_terminals(None).unwrap().len(),
    );
    // `main` is checked out in the main checkout: the space made on it is no linked worktree.
    let r = start_in_worktree(&f, &f.lead, &f.repo, "main");
    assert_eq!(r["isError"], true, "{r}");
    assert!(text(&r).contains("could not join"), "{}", text(&r));
    assert_eq!(space_count(&f), before, "the new space is closed");
    assert_eq!(f.client.list_terminals(None).unwrap().len(), terminals);
    assert_eq!(granted_spaces(&f), std::slice::from_ref(&f.repo));
}

fn add(f: &Fixture, caller: &str, grant: &str, source: &str, space: &str) -> bool {
    f.client
        .add_worktree_space_to_grant(&AgentGrantAddWorktreeSpace {
            caller_terminal_id: caller.to_owned(),
            grant: grant.to_owned(),
            source_space_id: source.to_owned(),
            space_id: space.to_owned(),
        })
        .is_ok()
}

/// A linked worktree of the repository `repo` (a directory of the fixture) on `branch`, and a
/// space on it.
fn worktree_space(f: &Fixture, repo: &str, branch: &str) -> String {
    let path = f.dir.join(format!("{repo}-{branch}"));
    git(
        &f.dir.join(repo),
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            branch,
            path.to_str().unwrap(),
        ],
    );
    space_on(&f.client, &path)
}

#[test]
fn the_add_refuses_another_repository_another_caller_and_a_grant_without_worktrees() {
    let f = fixture("add");
    let (id, _) = grant(&f, &[&f.repo], ALL, true);
    let ours = worktree_space(&f, "repo", "a1");
    let theirs = worktree_space(&f, "other", "b1");
    let other = sleeper(&f.client, &f.own, "other");

    assert!(
        !add(&f, &f.lead, &id, &f.repo, &theirs),
        "another repository"
    );
    assert!(!add(&f, &other, &id, &f.repo, &ours), "another caller");
    assert!(
        !add(&f, &f.lead, &id, &f.other, &ours),
        "a source outside the grant"
    );
    assert!(!add(&f, &f.lead, &id, &f.repo, &f.other), "a main checkout");
    assert!(
        !add(&f, &f.lead, "grant-nope", &f.repo, &ours),
        "an unknown grant"
    );
    assert_eq!(
        granted_spaces(&f),
        std::slice::from_ref(&f.repo),
        "nothing was added"
    );

    assert!(add(&f, &f.lead, &id, &f.repo, &ours));
    assert_eq!(granted_spaces(&f), [f.repo.clone(), ours]);

    // A new grant without worktrees replaces the first: neither adds a space now.
    let (plain, _) = grant(&f, &[&f.repo], ALL, false);
    let next = worktree_space(&f, "repo", "a2");
    assert!(!add(&f, &f.lead, &plain, &f.repo, &next), "no worktrees");
    assert!(!add(&f, &f.lead, &id, &f.repo, &next), "a replaced grant");
    assert_eq!(granted_spaces(&f), std::slice::from_ref(&f.repo));
}

/// The lane id the server stored for `space`.
fn status_of(f: &Fixture, space: &str) -> Option<String> {
    let spaces = f.client.list_spaces().unwrap();
    spaces
        .into_iter()
        .find(|s| s.id == space)
        .expect("the space")
        .status
}

#[test]
fn a_worktree_start_puts_the_new_space_in_the_start_lane() {
    let f = fixture("lane");
    grant(&f, &[&f.repo], ALL, true);
    // The default lanes: `in-progress` starts.
    let r = start_in_worktree(&f, &f.lead, &f.repo, "w1");
    assert_eq!(r["isError"], Value::Null, "{r}");
    let space = r["structuredContent"]["space"].as_str().unwrap();
    assert_eq!(status_of(&f, space).as_deref(), Some("in-progress"));
    // The lane flagged `start` of the user's config.
    let config = poimen_core::settings::config_path(&f.home);
    let lanes =
        r#", "spaces": {"board": {"lanes": [{"id": "todo"}, {"id": "doing", "start": true}]}}}"#;
    std::fs::write(
        &config,
        HARNESS.strip_suffix('}').unwrap().to_owned() + lanes,
    )
    .unwrap();
    let r = start_in_worktree(&f, &f.lead, &f.repo, "w2");
    let space = r["structuredContent"]["space"].as_str().unwrap();
    assert_eq!(status_of(&f, space).as_deref(), Some("doing"));
    // Lanes without a `start` lane: no status. A worker in the lead's own space makes none.
    let none = r#", "spaces": {"board": {"lanes": [{"id": "todo"}]}}}"#;
    std::fs::write(
        &config,
        HARNESS.strip_suffix('}').unwrap().to_owned() + none,
    )
    .unwrap();
    let r = start_in_worktree(&f, &f.lead, &f.repo, "w3");
    let space = r["structuredContent"]["space"].as_str().unwrap();
    assert_eq!(status_of(&f, space), None);
    assert_eq!(
        status_of(&f, &f.repo),
        None,
        "the lead's space does not move"
    );
}
