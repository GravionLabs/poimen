//! Starts in another space without asking (ADR 0034, #1791) through `poimen mcp` against an
//! in-process poimen-server, with a stand-in for the app. Unix-only.
#![cfg(unix)]

use crate::server_dir::ServerDir;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::protocol::{
    ClientInfo, ClientKind, Event, EventsSubscribe, TerminalCreate, TerminalStatus,
};
use poimen_console::mcp::{self, Env};
use poimen_server::{Config, Server};
use serde_json::{Value, json};

const WAIT: Duration = Duration::from_secs(20);
/// A question would wait this long: a free start that asks fails instead of passing.
const ASK_WAIT: Duration = Duration::from_secs(3);

/// The harness `worker` reports itself idle (OSC 7501) and then waits.
const HARNESS: &str = r#""harnesses": {"worker": {"command": ["sh", "-c",
    "printf '\\033]7501;state=idle:app=w\\007'; read l; printf '\\033]7501;state=working:app=w\\007'; sleep 60"]}}"#;

struct Fixture {
    _guard: ServerDir,
    dir: PathBuf,
    config: Config,
    client: Client,
    lead: String,
    other: String,
}

/// A server whose user config holds the `worker` harness and `agents`; the lead's space `own` and
/// another space `other`.
fn fixture(name: &str, agents: &str) -> Fixture {
    let guard = ServerDir::new(&format!("poimen-mcpcs-{name}-"));
    let dir = guard.canonicalize().unwrap();
    for sub in ["own", "other", "fresh"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    // A repository, for the worktree starts that share the limit.
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["commit", "-q", "--allow-empty", "-m", "init"],
        &["branch", "w1"],
    ] {
        let ok = crate::test_env::command("git", &dir)
            .arg("-C")
            .arg(dir.join("other"))
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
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
        pty_host: crate::server_dir::pty_host(&dir),
    };
    guard.serve(Server::bind(config.clone()).unwrap());
    let client = Client::new(&config.socket);
    let own = space_on(&client, &dir.join("own"));
    let other = space_on(&client, &dir.join("other"));
    let lead = client
        .create_terminal(&TerminalCreate {
            space_id: own,
            name: Some("lead".into()),
            command: Some(vec!["sh".into(), "-c".into(), "sleep 60".into()]),
            ..Default::default()
        })
        .unwrap()
        .id;
    Fixture {
        _guard: guard,
        dir,
        config,
        client,
        lead,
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

fn call(f: &Fixture, tool: &str, args: Value) -> Value {
    let env = Env {
        terminal_id: Some(&f.lead),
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

fn shell(f: &Fixture) -> Value {
    call(
        f,
        "start_shell",
        json!({"space": f.other, "command": ["sleep", "60"]}),
    )
}

fn agent(f: &Fixture) -> Value {
    call(
        f,
        "start_agent",
        json!({"space": f.other, "harness": "worker", "prompt": "do the work"}),
    )
}

fn new_space(f: &Fixture) -> Value {
    call(
        f,
        "create_space",
        json!({"directory": f.dir.join("fresh").display().to_string()}),
    )
}

fn terminal_of(r: &Value) -> String {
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

/// Runs `body` while a stand-in app answers every per-call question with `answer`; the texts of
/// the questions it saw.
fn with_app<R>(f: &Fixture, answer: bool, body: impl FnOnce() -> R) -> (R, Vec<String>) {
    let events = app(&f.client);
    let client = f.client.clone();
    let (stop, stopped) = mpsc::channel::<()>();
    let answering = thread::spawn(move || {
        let mut asked = Vec::new();
        loop {
            match events.recv_timeout(Duration::from_millis(20)) {
                Ok(Event::AgentConfirmRequested { id, text, .. }) => {
                    asked.push(text);
                    client.answer_agent_confirm(&id, answer).unwrap();
                }
                Ok(_) => {}
                Err(_) if stopped.try_recv().is_ok() => return asked,
                Err(_) => {}
            }
        }
    });
    let result = body();
    stop.send(()).unwrap();
    (result, answering.join().unwrap())
}

/// The next `agent.wrote` the app sees: its space and text. A question fails the test.
fn next_write(seen: &Receiver<Event>) -> (String, String) {
    let deadline = Instant::now() + WAIT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match seen.recv_timeout(left).expect("agent.wrote") {
            e @ Event::AgentConfirmRequested { .. } => panic!("a question: {e:?}"),
            Event::AgentWrote { space_id, text, .. } => return (space_id, text),
            _ => {}
        }
    }
}

const ALLOW: &str = r#"{"crossSpaceStarts": "allow"}"#;

#[test]
fn allowed_starts_need_no_app_and_no_grant_and_are_announced() {
    let f = fixture("allow", ALLOW);
    let seen = app(&f.client);
    let sh = terminal_of(&shell(&f));
    let (space, text) = next_write(&seen);
    assert_eq!(
        (space.as_str(), text.as_str()),
        (f.other.as_str(), "sleep 60")
    );
    let ag = terminal_of(&agent(&f));
    let (space, text) = next_write(&seen);
    assert_eq!(space, f.other);
    assert!(text.contains("do the work"), "{text}");
    let r = new_space(&f);
    assert_eq!(r["structuredContent"]["created"], true, "{r}");
    let (_, text) = next_write(&seen);
    assert!(text.contains("create a space"), "{text}");
    assert!(f.client.agent_grants().unwrap().grants.is_empty());
    // The caller prompts and stops what it started, in the other space.
    let r = call(&f, "write_terminal", json!({"terminal": sh, "text": "x"}));
    assert_eq!(r["isError"], Value::Null, "{r}");
    next_write(&seen);
    let r = call(&f, "prompt_agent", json!({"terminal": ag, "text": "go"}));
    assert_eq!(r["structuredContent"]["sent"], true, "{r}");
    next_write(&seen);
    for t in [&sh, &ag] {
        let r = call(
            &f,
            "stop_terminal",
            json!({"terminal": t, "mode": "close", "force": true}),
        );
        assert_eq!(r["isError"], Value::Null, "{r}");
        next_write(&seen);
    }
    // What the server recorded as the reason of each write (#2524).
    let reasons: Vec<_> = crate::agents_log::of(&f.dir, "write")
        .iter()
        .map(|l| {
            let text = |k: &str| l[k].as_str().unwrap().to_owned();
            (text("action"), text("allowed_by"))
        })
        .collect();
    let expected = [
        ("start_shell", "cross_space_setting"),
        ("start_agent", "cross_space_setting"),
        ("create_space", "cross_space_setting"),
        ("write_terminal", "own_terminal"),
        ("prompt_agent", "own_terminal"),
        ("stop_terminal", "own_terminal"),
        ("stop_terminal", "own_terminal"),
    ]
    .map(|(a, b)| (a.to_owned(), b.to_owned()));
    assert_eq!(reasons, expected);
}

#[test]
fn the_notice_of_an_unasked_start_names_the_variables_without_values() {
    let f = fixture("notice", ALLOW);
    let seen = app(&f.client);
    let cwd = f.dir.join("other").display().to_string();
    // The other space, which the setting allows, and the own one (no `space`).
    for space in [json!(f.other), Value::Null] {
        let r = call(
            &f,
            "start_shell",
            json!({"space": space, "command": ["sleep", "60"], "cwd": cwd,
                   "env": {"API_TOKEN": "s3cret"}}),
        );
        terminal_of(&r);
        let (_, text) = next_write(&seen);
        assert_eq!(text, format!("sleep 60\ncwd: {cwd}\nenv: API_TOKEN"));
    }
}

#[test]
fn a_terminal_the_caller_did_not_start_still_asks() {
    let f = fixture("not-own", ALLOW);
    let theirs = f
        .client
        .create_terminal(&TerminalCreate {
            space_id: f.other.clone(),
            command: Some(vec!["sleep".into(), "60".into()]),
            ..Default::default()
        })
        .unwrap()
        .id;
    let (r, asked) = with_app(&f, false, || {
        call(
            &f,
            "write_terminal",
            json!({"terminal": theirs, "text": "x"}),
        )
    });
    refused(&r, "declined");
    assert_eq!(asked.len(), 1, "{asked:?}");
    let (r, asked) = with_app(&f, false, || {
        call(
            &f,
            "stop_terminal",
            json!({"terminal": theirs, "mode": "close", "force": true}),
        )
    });
    refused(&r, "declined");
    assert_eq!(asked.len(), 1, "{asked:?}");
    let live = f.client.list_terminals(None).unwrap();
    assert!(
        live.iter()
            .any(|t| t.id == theirs && t.status != TerminalStatus::Exited)
    );
}

#[test]
fn ask_absent_and_invalid_values_ask_as_before() {
    for (name, agents) in [
        ("ask", r#"{"crossSpaceStarts": "ask"}"#),
        ("absent", "{}"),
        ("bool", r#"{"crossSpaceStarts": true}"#),
        ("case", r#"{"crossSpaceStarts": "Allow"}"#),
    ] {
        let f = fixture(name, agents);
        let before = terminals(&f);
        let (rs, asked) = with_app(&f, false, || [shell(&f), agent(&f), new_space(&f)]);
        for r in &rs {
            refused(r, "declined");
        }
        assert_eq!(asked.len(), 3, "{name}: {asked:?}");
        assert_eq!(terminals(&f), before, "{name}: nothing was started");
    }
}

#[test]
fn an_agent_over_the_shared_limit_is_refused_and_a_shell_never_is() {
    let f = fixture(
        "limit",
        r#"{"crossSpaceStarts": "allow", "worktreeStartLimit": 1}"#,
    );
    let (first, asked) = with_app(&f, false, || agent(&f));
    terminal_of(&first);
    assert!(asked.is_empty(), "{asked:?}");
    let before = terminals(&f);
    let (second, asked) = with_app(&f, true, || agent(&f));
    refused(&second, "limit of 1 agents");
    assert!(asked.is_empty(), "nobody is asked: {asked:?}");
    assert_eq!(terminals(&f), before);
    // Shells are not counted and not refused, however many there are.
    for _ in 0..3 {
        terminal_of(&shell(&f));
    }
}

#[test]
fn worktree_starts_and_these_starts_share_one_limit() {
    let f = fixture(
        "shared",
        r#"{"crossSpaceStarts": "allow", "worktreeStarts": "allow", "worktreeStartLimit": 1}"#,
    );
    let r = call(
        &f,
        "start_agent",
        json!({"space": f.other, "harness": "worker", "worktree": {"branch": "w1"}}),
    );
    terminal_of(&r);
    refused(&agent(&f), "limit of 1 agents");
    terminal_of(&shell(&f));
}
