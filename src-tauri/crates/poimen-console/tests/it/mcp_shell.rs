//! `start_shell` (#1181) against an in-process poimen-server on a temporary socket. Unix-only.
#![cfg(unix)]

use crate::server_dir::ServerDir;
use std::io::Cursor;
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

struct Fixture {
    dir: ServerDir,
    client: Client,
    own_space: String,
    other_space: String,
    caller: String,
}

fn fixture(name: &str) -> Fixture {
    let dir = ServerDir::new(&format!("poimen-mcps-{name}-"));
    std::fs::create_dir_all(dir.join("work")).unwrap();
    std::fs::create_dir_all(dir.join("other")).unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: None,
        pty_host: crate::server_dir::pty_host(&dir),
    };
    let server = Server::bind(config.clone()).unwrap();
    dir.serve(server);
    let client = Client::new(&config.socket);
    let make_space = |name: &str| {
        let path = dir.join(name).canonicalize().unwrap();
        client
            .create_space(name, &path.display().to_string())
            .unwrap()
            .id
    };
    let own_space = make_space("work");
    let other_space = make_space("other");
    let caller = client
        .create_terminal(&TerminalCreate {
            space_id: own_space.clone(),
            name: Some("lead".into()),
            command: Some(vec!["sh".into(), "-c".into(), "sleep 60".into()]),
            ..Default::default()
        })
        .unwrap()
        .id;
    Fixture {
        dir,
        client,
        own_space,
        other_space,
        caller,
    }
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

fn call(client: &Client, terminal: Option<&str>, wait: Duration, args: Value) -> Value {
    let env = Env {
        terminal_id: terminal,
        home: None,
        confirm_wait: wait,
        events_dir: None,
    };
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "start_shell", "arguments": args}});
    let mut out = Vec::new();
    mcp::serve_with(client, &env, Cursor::new(format!("{msg}\n")), &mut out).unwrap();
    let line = String::from_utf8(out).unwrap();
    serde_json::from_str::<Value>(line.lines().next().unwrap()).unwrap()["result"].clone()
}

fn text(result: &Value) -> String {
    result["content"][0]["text"].as_str().unwrap().to_owned()
}

/// Polls `read_terminal` of the new terminal until its text has `needle`.
fn screen_has(client: &Client, terminal: &str, needle: &str) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": "read_terminal", "arguments": {"terminal": terminal}}});
        let mut out = Vec::new();
        let env = Env {
            terminal_id: None,
            home: None,
            confirm_wait: Duration::from_secs(1),
            events_dir: None,
        };
        mcp::serve_with(client, &env, Cursor::new(format!("{msg}\n")), &mut out).unwrap();
        let r: Value =
            serde_json::from_str(String::from_utf8(out).unwrap().lines().next().unwrap()).unwrap();
        if r["result"]["structuredContent"]["text"]
            .as_str()
            .is_some_and(|t| t.contains(needle))
        {
            return true;
        }
        pause();
    }
    false
}

/// One polling step; parks the thread (a condition is polled, never a fixed wait).
fn pause() {
    thread::park_timeout(Duration::from_millis(100));
}

const WAIT: Duration = Duration::from_secs(30);

#[test]
fn runs_the_command_in_the_own_space_and_the_pane_stays_after_it_ends() {
    let f = fixture("own");
    let rx = app(&f.client);
    let r = call(
        &f.client,
        Some(&f.caller),
        WAIT,
        json!({"command": ["sh", "-c", "echo $GREETING from $(pwd); exit 3"],
               "name": "loop", "env": {"GREETING": "hello"}}),
    );
    assert_eq!(r["isError"], Value::Null, "{r}");
    let id = r["structuredContent"]["terminal"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(r["structuredContent"]["space"], f.own_space);
    let cwd = f.dir.join("work").canonicalize().unwrap();
    assert!(
        screen_has(&f.client, &id, &format!("hello from {}", cwd.display())),
        "the command's output is readable"
    );
    // The command ended: the terminal is still listed, exited, with its exit code.
    let deadline = Instant::now() + Duration::from_secs(10);
    let t = loop {
        let t = f
            .client
            .list_terminals(None)
            .unwrap()
            .into_iter()
            .find(|t| t.id == id)
            .expect("the terminal stays listed");
        if t.status == TerminalStatus::Exited || Instant::now() > deadline {
            break t;
        }
        pause();
    };
    assert_eq!(
        (t.status, t.exit_code, t.name.as_str()),
        (TerminalStatus::Exited, Some(3), "loop")
    );
    assert_eq!(t.started_by.as_deref(), Some(f.caller.as_str()));
    // No confirmation was asked in the own space.
    while let Ok(e) = rx.try_recv() {
        assert!(!matches!(e, Event::AgentConfirmRequested { .. }));
    }
}

#[test]
fn cwd_is_honored() {
    let f = fixture("cwd");
    let other = f.dir.join("other").canonicalize().unwrap();
    let r = call(
        &f.client,
        Some(&f.caller),
        WAIT,
        json!({"command": ["pwd"], "cwd": other.display().to_string()}),
    );
    let id = r["structuredContent"]["terminal"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(screen_has(&f.client, &id, &other.display().to_string()));
}

#[test]
fn another_space_needs_the_user_and_a_decline_creates_nothing() {
    let f = fixture("other");
    let rx = app(&f.client);
    let answering = {
        let client = f.client.clone();
        thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                let e = rx.recv_timeout(left).expect("the question");
                if let Event::AgentConfirmRequested { id, text, .. } = e {
                    client.answer_agent_confirm(&id, false).unwrap();
                    return text;
                }
            }
        })
    };
    let before = f.client.list_terminals(None).unwrap().len();
    let r = call(
        &f.client,
        Some(&f.caller),
        WAIT,
        json!({"command": ["echo", "hi"], "space": f.other_space}),
    );
    assert_eq!(r["isError"], true, "{r}");
    assert!(text(&r).contains("declined"), "{r}");
    assert_eq!(answering.join().unwrap(), "echo hi");
    assert_eq!(f.client.list_terminals(None).unwrap().len(), before);
}

#[test]
fn another_space_runs_after_approval() {
    let f = fixture("approve");
    let rx = app(&f.client);
    let client = f.client.clone();
    thread::spawn(move || {
        for e in rx {
            if let Event::AgentConfirmRequested { id, .. } = e {
                client.answer_agent_confirm(&id, true).unwrap();
                return;
            }
        }
    });
    let r = call(
        &f.client,
        Some(&f.caller),
        WAIT,
        json!({"command": ["echo", "approved-run"], "space": f.other_space}),
    );
    assert_eq!(r["isError"], Value::Null, "{r}");
    assert_eq!(r["structuredContent"]["space"], f.other_space);
    let id = r["structuredContent"]["terminal"].as_str().unwrap();
    assert!(screen_has(&f.client, id, "approved-run"));
}

/// Approves the one question of a `start_shell` into the other space; the text the user was asked
/// with and the text of the write notice.
fn asked_and_announced(f: &Fixture, mut args: Value) -> (String, String) {
    args["space"] = json!(f.other_space);
    let rx = app(&f.client);
    let client = f.client.clone();
    let seen = thread::spawn(move || {
        let deadline = Instant::now() + WAIT;
        let mut asked = String::new();
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match rx
                .recv_timeout(left)
                .expect("the question, then the notice")
            {
                Event::AgentConfirmRequested { id, text, .. } => {
                    asked = text;
                    client.answer_agent_confirm(&id, true).unwrap();
                }
                Event::AgentWrote { text, .. } => return (asked, text),
                _ => {}
            }
        }
    });
    let r = call(&f.client, Some(&f.caller), WAIT, args);
    assert_eq!(r["isError"], Value::Null, "{r}");
    seen.join().unwrap()
}

#[test]
fn the_question_shows_directory_and_environment_and_the_notice_no_values() {
    let f = fixture("shown");
    let dir = f.dir.join("work").canonicalize().unwrap();
    let dir = dir.display();
    let (asked, announced) = asked_and_announced(
        &f,
        json!({"command": ["make", "test"], "cwd": dir.to_string(),
               "env": {"PATH": "/tmp/bin:/usr/bin", "API_TOKEN": "s3cret"}}),
    );
    assert_eq!(
        asked,
        format!("make test\ncwd: {dir}\nAPI_TOKEN=s3cret\nPATH=/tmp/bin:/usr/bin")
    );
    assert_eq!(
        announced,
        format!("make test\ncwd: {dir}\nenv: API_TOKEN\nenv: PATH")
    );
}

#[test]
fn a_line_break_cannot_look_like_a_line_of_its_own() {
    let f = fixture("breaks");
    // A directory with a line break in its name, so that the start itself succeeds.
    let dir = f.dir.join("a\nb");
    std::fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap().display().to_string();
    let (asked, announced) = asked_and_announced(
        &f,
        json!({"command": ["echo", "a\nPATH=/x", "b\r\u{2028}c"], "cwd": dir,
               "env": {"A\nB": "1\nPATH=/evil"}}),
    );
    let shown = dir.replace('\n', "\\n");
    let head = format!("echo a\\nPATH=/x b\\r\\u{{2028}}c\ncwd: {shown}");
    assert_eq!(asked, format!("{head}\nA\\nB=1\\nPATH=/evil"));
    assert_eq!(announced, format!("{head}\nenv: A\\nB"));
}

#[test]
fn refused_without_an_app_or_outside_a_poimen_terminal() {
    let f = fixture("refused");
    let r = call(
        &f.client,
        Some(&f.caller),
        Duration::from_secs(2),
        json!({"command": ["echo", "x"], "space": f.other_space}),
    );
    assert_eq!(r["isError"], true);
    assert!(text(&r).contains("not open"), "{r}");
    let r = call(
        &f.client,
        None,
        WAIT,
        json!({"command": ["echo", "x"], "space": f.own_space}),
    );
    assert_eq!(r["isError"], true);
    assert!(text(&r).contains("POIMEN_TERMINAL_ID"), "{r}");
}

#[test]
fn bad_arguments_are_tool_errors() {
    let f = fixture("bad");
    for args in [
        json!({}),
        json!({"command": "node x.mts"}),
        json!({"command": []}),
        json!({"command": [1]}),
        json!({"command": ["echo"], "env": {"A=B": "x"}}),
        json!({"command": ["echo"], "bogus": 1}),
        json!({"command": ["echo"], "space": "nope"}),
    ] {
        let r = call(&f.client, Some(&f.caller), WAIT, args.clone());
        assert_eq!(r["isError"], true, "{args}: {r}");
    }
}
