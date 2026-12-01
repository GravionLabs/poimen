//! The worktree start rule (ADR 0026, #1554) through `poimen mcp` against an in-process
//! poimen-server, with a stand-in for the app. Unix-only.
#![cfg(unix)]

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::io::Cursor;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::protocol::{
    AgentGrantAnswer, AgentWorktreeRegister, AgentWorktreeRuleAnswer, ClientInfo, ClientKind,
    Event, EventsSubscribe, TerminalCreate, WorktreeStartMode,
};
use poimen_console::mcp::{self, Env};
use poimen_server::{Config, PtyHost, Server};
use serde_json::{Value, json};

/// The safety net of a wait for an event.
const WAIT: Duration = Duration::from_secs(20);
/// A question would wait this long: a free start that asks fails instead of passing.
const ASK_WAIT: Duration = Duration::from_secs(3);

/// The harness `worker` reports itself idle (OSC 7501), and after a prompt was typed working;
/// the next line makes it done.
const HARNESS: &str = r#""harnesses": {"quiet": {"command": ["opencode"]}, "worker": {"command": ["sh", "-c",
    "printf '\\033]7501;state=idle:app=w\\007'; read l; printf '\\033]7501;state=working:app=w\\007'; read l; printf '\\033]7501;state=done:app=w\\007'; sleep 60"]}}"#;

struct Fixture {
    /// Ends the server and removes the directory.
    guard: ServerDir,
    config: Config,
    client: Client,
    /// The lead's own space (a repository too) and its terminal, and another repository's space.
    own: String,
    lead: String,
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

/// A server whose user config holds the `worker` harness and `agents`.
fn fixture(name: &str, agents: &str) -> Fixture {
    let guard = ServerDir::new(&format!("poimen-mcpwr-{name}-"));
    let dir = guard.canonicalize().unwrap();
    for repo in ["own", "other"] {
        let repo = dir.join(repo);
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "init"]);
        for b in ["w1", "w2", "w3", "x"] {
            git(&repo, &["branch", b]);
        }
    }
    let home = dir.join("home");
    let file = poimen_core::settings::config_path(&home);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, format!("{{{HARNESS}, \"agents\": {agents}}}")).unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: Some(home),
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    guard.serve(Server::bind(config.clone()).unwrap());
    let client = Client::new(&config.socket);
    let own = space_on(&client, &dir.join("own"));
    let other = space_on(&client, &dir.join("other"));
    let lead = sleeper(&client, &own, "lead");
    Fixture {
        guard,
        config,
        client,
        own,
        lead,
        other,
    }
}

const ALLOW: &str = r#"{"worktreeStarts": "allow"}"#;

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

fn call(f: &Fixture, terminal: &str, tool: &str, args: Value) -> Value {
    let env = Env {
        terminal_id: Some(terminal),
        home: f.config.home.clone(),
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

fn start(f: &Fixture, from: &str, space: &str, branch: &str) -> Value {
    call(
        f,
        from,
        "start_agent",
        json!({"space": space, "harness": "worker", "name": branch, "prompt": "do the work",
               "worktree": {"branch": branch}}),
    )
}

/// The terminal of a start that succeeded.
fn started(r: &Value) -> String {
    assert_eq!(r["isError"], Value::Null, "{r}");
    r["structuredContent"]["terminal"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn refused(r: &Value, why: &str) {
    assert_eq!(r["isError"], true, "{r}");
    let text = r["content"][0]["text"].as_str().unwrap_or("");
    assert!(text.contains(why), "`{why}` not in: {text}");
}

fn terminals(f: &Fixture) -> usize {
    f.client.list_terminals(None).unwrap().len()
}

fn no_question(seen: &Receiver<Event>) {
    while let Ok(e) = seen.try_recv() {
        assert!(
            !matches!(
                e,
                Event::AgentConfirmRequested { .. } | Event::AgentWorktreeRuleRequested { .. }
            ),
            "{e:?}"
        );
    }
}

/// The next `agent.wrote` the app sees: its repository and text. A question fails the test.
fn next_write(seen: &Receiver<Event>) -> (Option<String>, String) {
    let deadline = Instant::now() + WAIT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match seen.recv_timeout(left).expect("agent.wrote") {
            e
            @ (Event::AgentConfirmRequested { .. } | Event::AgentWorktreeRuleRequested { .. }) => {
                panic!("a question: {e:?}")
            }
            Event::AgentWrote {
                repository, text, ..
            } => return (repository, text),
            _ => {}
        }
    }
}

/// What the stand-in app saw while it answered.
#[derive(Debug, Default)]
struct Asked {
    /// The repository and the limit of each rule question.
    rule: Vec<(String, u32)>,
    /// The text of each per-call question.
    confirm: Vec<String>,
}

/// An app that answers every rule question with `rule` (`None`: not at all) and every per-call
/// question with `confirm`, while `f` runs; what it was asked.
fn with_app<R>(
    fx: &Fixture,
    rule: Option<(bool, Option<u32>)>,
    confirm: bool,
    f: impl FnOnce() -> R,
) -> (R, Asked) {
    let events = app(&fx.client);
    let client = fx.client.clone();
    let (stop, stopped) = mpsc::channel::<()>();
    let answering = thread::spawn(move || {
        let mut asked = Asked::default();
        loop {
            match events.recv_timeout(Duration::from_millis(20)) {
                Ok(Event::AgentWorktreeRuleRequested {
                    id,
                    repository,
                    limit,
                    ..
                }) => {
                    asked.rule.push((repository, limit));
                    if let Some((allow, limit)) = rule {
                        client
                            .answer_worktree_rule(&AgentWorktreeRuleAnswer { id, allow, limit })
                            .unwrap();
                    }
                }
                Ok(Event::AgentConfirmRequested { id, text, .. }) => {
                    asked.confirm.push(text);
                    client.answer_agent_confirm(&id, confirm).unwrap();
                }
                Ok(_) => {}
                Err(_) if stopped.try_recv().is_ok() => return asked,
                Err(_) => {}
            }
        }
    });
    let result = f();
    stop.send(()).unwrap();
    (result, answering.join().unwrap())
}

fn setting(f: &Fixture) -> (WorktreeStartMode, u32) {
    let s = poimen_core::worktree_rule::load(f.config.home.as_ref().unwrap());
    (s.mode, s.limit)
}

#[test]
fn an_allowed_start_needs_no_dialog_in_any_space_and_its_caller_prompts_and_stops_it() {
    let f = fixture("free", ALLOW);
    let seen = app(&f.client);
    for space in [&f.own, &f.other] {
        let r = start(&f, &f.lead, space, "w1");
        let worker = started(&r);
        assert_eq!(r["structuredContent"]["worktree"]["created"], true, "{r}");
        let (repository, text) = next_write(&seen);
        let cwd = f.client.list_spaces().unwrap();
        let cwd = &cwd.iter().find(|s| s.id == *space).unwrap().cwd;
        assert_eq!(repository.as_ref(), Some(cwd), "the repository is named");
        assert!(text.contains("do the work"), "the prompt is shown: {text}");

        let r = call(
            &f,
            &f.lead,
            "prompt_agent",
            json!({"terminal": worker, "text": "go"}),
        );
        assert_eq!(r["structuredContent"]["sent"], true, "{r}");
        next_write(&seen);
        let r = call(
            &f,
            &f.lead,
            "stop_terminal",
            json!({"terminal": worker, "mode": "close", "force": true}),
        );
        assert_eq!(r["isError"], Value::Null, "{r}");
        next_write(&seen);
    }
    no_question(&seen);
    assert!(f.client.agent_grants().unwrap().grants.is_empty());
}

#[test]
fn a_new_space_start_is_free_too_and_other_writes_still_ask() {
    let f = fixture("new-space", ALLOW);
    let (r, asked) = with_app(&f, None, true, || {
        call(
            &f,
            &f.lead,
            "start_agent",
            json!({"space": f.other, "harness": "worker", "worktree": {"branch": "w1"},
                   "new_space": true}),
        )
    });
    let worker = started(&r);
    assert!(
        asked.confirm.is_empty() && asked.rule.is_empty(),
        "{asked:?}"
    );
    let space = r["structuredContent"]["space"].as_str().unwrap().to_owned();
    // A shell in that space, a start without a worktree and typing into a terminal still ask.
    for (tool, args) in [
        ("start_shell", json!({"space": space, "command": ["true"]})),
        (
            "start_agent",
            json!({"space": f.other, "harness": "worker"}),
        ),
        (
            "write_terminal",
            json!({"terminal": sleeper(&f.client, &f.other, "pane"), "text": "ls"}),
        ),
    ] {
        let (r, asked) = with_app(&f, None, false, || call(&f, &f.lead, tool, args));
        refused(&r, "declined");
        assert_eq!(asked.confirm.len(), 1, "{tool}");
    }
    // Another terminal does not own the worker.
    let other = sleeper(&f.client, &f.own, "other-agent");
    for tool in ["prompt_agent", "stop_terminal"] {
        let args = match tool {
            "prompt_agent" => json!({"terminal": worker, "text": "go"}),
            _ => json!({"terminal": worker}),
        };
        let (r, asked) = with_app(&f, None, false, || call(&f, &other, tool, args));
        refused(&r, "declined");
        assert_eq!(asked.confirm.len(), 1, "{tool}");
    }
}

#[test]
fn a_start_over_the_limit_is_refused_by_name_and_a_changed_limit_holds_at_once() {
    let f = fixture(
        "limit",
        r#"{"worktreeStarts": "allow", "worktreeStartLimit": 1}"#,
    );
    let first = started(&start(&f, &f.lead, &f.own, "w1"));
    let before = terminals(&f);
    let spaces = f.client.list_spaces().unwrap().len();
    let (r, asked) = with_app(&f, None, true, || start(&f, &f.lead, &f.other, "w2"));
    refused(&r, "limit of 1 agents");
    assert!(
        asked.confirm.is_empty() && asked.rule.is_empty(),
        "{asked:?}"
    );
    assert_eq!(terminals(&f), before);
    assert_eq!(f.client.list_spaces().unwrap().len(), spaces);
    assert!(
        !f.guard.join("other-w2").exists(),
        "no worktree was made for a refused start"
    );

    // The server refuses on its own too, so two starts at once cannot both pass.
    let extra = f
        .client
        .create_terminal(&TerminalCreate {
            space_id: f.own.clone(),
            started_by: Some(f.lead.clone()),
            ..Default::default()
        })
        .unwrap()
        .id;
    let register = AgentWorktreeRegister {
        caller_terminal_id: f.lead.clone(),
        terminal_id: extra.clone(),
        by_rule: true,
    };
    let error = f.client.register_worktree_worker(&register).unwrap_err();
    assert!(error.to_string().contains("limit of 1"), "{error}");
    f.client.close_terminal(&extra).unwrap();

    // The user raises the limit: it holds for the next start.
    let home = f.config.home.as_ref().unwrap();
    poimen_core::worktree_rule::save(home, Some(true), Some(2)).unwrap();
    started(&start(&f, &f.lead, &f.other, "w2"));
    refused(&start(&f, &f.lead, &f.own, "w3"), "limit of 2 agents");

    // A worker that is done frees its place.
    for text in ["go", "finish"] {
        f.client.input(&first, &format!("{text}\r")).unwrap();
    }
    let deadline = Instant::now() + WAIT;
    while f.client.worktree_rule(&f.lead).unwrap().running > 1 {
        assert!(Instant::now() < deadline, "the worker never was done");
        thread::yield_now();
    }
    started(&start(&f, &f.lead, &f.own, "w3"));
}

#[test]
fn what_a_worker_starts_counts_against_the_first_caller() {
    let f = fixture(
        "chain",
        r#"{"worktreeStarts": "allow", "worktreeStartLimit": 2}"#,
    );
    let worker = started(&start(&f, &f.lead, &f.own, "w1"));
    let seen = app(&f.client);
    let grandchild = started(&start(&f, &worker, &f.other, "w2"));
    next_write(&seen);
    assert_eq!(f.client.worktree_rule(&f.lead).unwrap().running, 2);
    refused(&start(&f, &grandchild, &f.own, "w3"), "limit of 2 agents");
    refused(&start(&f, &worker, &f.own, "w3"), "limit of 2 agents");
    refused(&start(&f, &f.lead, &f.own, "w3"), "limit of 2 agents");
    // An agent a worker starts without a worktree counts as well.
    let r = call(
        &f,
        &worker,
        "stop_terminal",
        json!({"terminal": grandchild}),
    );
    assert_eq!(r["isError"], Value::Null, "{r}");
    f.client.close_terminal(&grandchild).unwrap();
    started(&call(
        &f,
        &worker,
        "start_agent",
        json!({"harness": "worker"}),
    ));
    refused(&start(&f, &f.lead, &f.own, "w3"), "limit of 2 agents");
    // Another chain has a limit of its own.
    let other = sleeper(&f.client, &f.own, "other-lead");
    started(&start(&f, &other, &f.other, "w3"));
}

#[test]
fn the_first_start_asks_once_and_a_yes_saves_the_setting_and_the_limit() {
    let f = fixture("ask-yes", "{}");
    assert_eq!(setting(&f), (WorktreeStartMode::Unset, 4));
    let (r, asked) = with_app(&f, Some((true, Some(7))), false, || {
        start(&f, &f.lead, &f.other, "w1")
    });
    started(&r);
    assert_eq!(asked.rule.len(), 1, "{asked:?}");
    assert!(asked.rule[0].0.ends_with("/other"), "{asked:?}");
    assert_eq!(asked.rule[0].1, 4, "the default limit is shown");
    assert!(asked.confirm.is_empty(), "{asked:?}");
    assert_eq!(setting(&f), (WorktreeStartMode::Allow, 7));
    let (r, asked) = with_app(&f, None, false, || start(&f, &f.lead, &f.own, "w2"));
    started(&r);
    assert!(
        asked.confirm.is_empty() && asked.rule.is_empty(),
        "{asked:?}"
    );
}

/// A start after the rule question ended without a yes: asked per call, also in the own space.
fn asks_per_call(f: &Fixture) {
    for space in [&f.own, &f.other] {
        let before = terminals(f);
        let (r, asked) = with_app(f, None, false, || start(f, &f.lead, space, "w2"));
        refused(&r, "declined");
        assert!(asked.rule.is_empty(), "the question came again: {asked:?}");
        assert_eq!(asked.confirm.len(), 1);
        assert_eq!(terminals(f), before);
    }
    // A confirmed worker is not owned: prompting it in another space asks.
    let (r, _) = with_app(f, None, true, || start(f, &f.lead, &f.other, "w3"));
    let worker = started(&r);
    let (r, asked) = with_app(f, None, false, || {
        call(
            f,
            &f.lead,
            "prompt_agent",
            json!({"terminal": worker, "text": "go"}),
        )
    });
    refused(&r, "declined");
    assert_eq!(asked.confirm.len(), 1);
}

#[test]
fn a_no_is_saved_and_the_starts_ask_per_call() {
    let f = fixture("ask-no", "{}");
    let (r, asked) = with_app(&f, Some((false, Some(9))), true, || {
        start(&f, &f.lead, &f.own, "w1")
    });
    started(&r);
    assert_eq!((asked.rule.len(), asked.confirm.len()), (1, 1), "{asked:?}");
    assert_eq!(setting(&f), (WorktreeStartMode::Ask, 4));
    asks_per_call(&f);
}

#[test]
fn no_answer_is_saved_as_a_no() {
    let f = fixture("ask-silent", "{}");
    let (r, asked) = with_app(&f, None, true, || start(&f, &f.lead, &f.own, "w1"));
    started(&r);
    assert_eq!((asked.rule.len(), asked.confirm.len()), (1, 1), "{asked:?}");
    assert_eq!(setting(&f), (WorktreeStartMode::Ask, 4));
}

#[test]
fn without_an_app_nobody_was_asked_and_nothing_is_saved() {
    let f = fixture("no-app", "{}");
    refused(&start(&f, &f.lead, &f.own, "w1"), "poimen is not open");
    assert_eq!(setting(&f), (WorktreeStartMode::Unset, 4));
}

#[test]
fn two_first_starts_at_once_ask_one_question() {
    let f = fixture("ask-twice", "{}");
    let (results, asked) = with_app(&f, Some((true, None)), false, || {
        thread::scope(|s| {
            let a = s.spawn(|| start(&f, &f.lead, &f.own, "w1"));
            let b = s.spawn(|| start(&f, &f.lead, &f.other, "w2"));
            [a.join().unwrap(), b.join().unwrap()]
        })
    });
    for r in &results {
        started(r);
    }
    assert_eq!(asked.rule.len(), 1, "{asked:?}");
}

#[test]
fn the_answer_and_the_own_workers_hold_after_a_restart() {
    let f = fixture("restart", "{}");
    let (r, _) = with_app(&f, Some((true, Some(2))), false, || {
        start(&f, &f.lead, &f.other, "w1")
    });
    let worker = started(&r);
    f.client.shutdown_keeping_terminals().unwrap();
    let deadline = Instant::now() + WAIT;
    let server = loop {
        // The old server releases its socket when it is done.
        match Server::bind(f.config.clone()) {
            Ok(server) => break server,
            Err(e) => assert!(Instant::now() < deadline, "no second server: {e}"),
        }
        thread::yield_now();
    };
    f.guard.serve(server);
    assert_eq!(f.client.worktree_rule(&f.lead).unwrap().running, 1);
    let (results, asked) = with_app(&f, None, false, || {
        let prompt = call(
            &f,
            &f.lead,
            "prompt_agent",
            json!({"terminal": worker, "text": "go"}),
        );
        [prompt, start(&f, &f.lead, &f.own, "w2")]
    });
    assert_eq!(results[0]["structuredContent"]["sent"], true, "{results:?}");
    started(&results[1]);
    assert!(
        asked.confirm.is_empty() && asked.rule.is_empty(),
        "{asked:?}"
    );
    refused(&start(&f, &f.lead, &f.own, "w3"), "limit of 2 agents");
}

#[test]
fn reusing_the_own_workers_worktree_is_free_and_any_other_asks() {
    let f = fixture("reuse", ALLOW);
    let seen = app(&f.client);
    started(&start(&f, &f.lead, &f.own, "w1"));
    let r = start(&f, &f.lead, &f.own, "w1");
    started(&r);
    assert_eq!(r["structuredContent"]["worktree"]["created"], false, "{r}");
    no_question(&seen);
    drop(seen);

    // Another caller's worker is not this one's.
    let other = sleeper(&f.client, &f.own, "other-lead");
    let (r, asked) = with_app(&f, None, false, || start(&f, &other, &f.own, "w1"));
    refused(&r, "declined");
    assert!(asked.confirm[0].contains("reuses the existing worktree"));

    // The user's own worktree: with nothing open, with a space on it, with a pane in that space.
    let path = f.guard.canonicalize().unwrap().join("user-x");
    git(
        &f.guard.join("own"),
        &["worktree", "add", "-q", path.to_str().unwrap(), "x"],
    );
    let ask = || {
        let (r, asked) = with_app(&f, None, false, || start(&f, &f.lead, &f.own, "x"));
        refused(&r, "declined");
        assert_eq!(asked.confirm.len(), 1, "{asked:?}");
    };
    ask();
    let space = space_on(&f.client, &path);
    ask();
    sleeper(&f.client, &space, "mine");
    ask();
}

#[test]
fn a_worker_cannot_be_registered_for_another_caller_or_while_the_setting_asks() {
    let f = fixture("register", r#"{"worktreeStarts": "ask"}"#);
    let pane = sleeper(&f.client, &f.own, "pane");
    let register = |terminal: &str, by_rule| {
        f.client.register_worktree_worker(&AgentWorktreeRegister {
            caller_terminal_id: f.lead.clone(),
            terminal_id: terminal.into(),
            by_rule,
        })
    };
    assert!(register(&pane, true).is_err(), "not started by the caller");
    let child = f
        .client
        .create_terminal(&TerminalCreate {
            space_id: f.own.clone(),
            started_by: Some(f.lead.clone()),
            ..Default::default()
        })
        .unwrap()
        .id;
    assert!(register(&child, true).is_err(), "the setting asks");
    assert!(register(&child, false).is_ok());
    assert!(!f.client.owns_worktree_worker(&f.lead, &child));
}

#[test]
fn a_hookless_harness_under_a_grant_starts_free_when_the_rule_allows_it() {
    let f = fixture("hookless", ALLOW);
    let events = app(&f.client);
    let client = f.client.clone();
    let granting = thread::spawn(move || {
        loop {
            if let Event::AgentGrantRequested { id, .. } = events.recv_timeout(WAIT).unwrap() {
                let answer = AgentGrantAnswer {
                    id,
                    approve: true,
                    spaces: None,
                    max_agents: None,
                    worktrees: None,
                };
                client.answer_agent_grant(&answer).unwrap();
                return;
            }
        }
    });
    let r = call(
        &f,
        &f.lead,
        "request_grant",
        json!({"plan": "workers", "spaces": [f.own], "tools": ["start_agent"],
               "max_agents": 2, "worktrees": true}),
    );
    granting.join().unwrap();
    assert_eq!(r["structuredContent"]["granted"], true, "{r}");
    let (r, asked) = with_app(&f, None, false, || {
        call(
            &f,
            &f.lead,
            "start_agent",
            json!({"space": f.own, "harness": "quiet", "worktree": {"branch": "w1"}}),
        )
    });
    let worker = started(&r);
    assert!(asked.confirm.is_empty(), "{asked:?}");
    assert!(f.client.owns_worktree_worker(&f.lead, &worker));
    assert_eq!(f.client.worktree_rule(&f.lead).unwrap().running, 1);
}
