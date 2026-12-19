//! `poimen mcp` runs long tool calls off its receive loop (#2303): other requests and stream
//! notifications go on, and `notifications/cancelled` ends a wait. Unix-only.
#![cfg(unix)]

#[path = "support/mcp_session.rs"]
mod mcp_session;
#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use mcp_session::{Session, with_session};
use server_dir::ServerDir;
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::protocol::{AgentStatus, TerminalCreate};
use poimen_console::mcp::Env;
use poimen_server::{Config, PtyHost, Server};
use serde_json::{Value, json};

const SECOND: Duration = Duration::from_secs(1);

struct Fixture {
    _dir: ServerDir,
    client: Client,
    space: String,
}

fn fixture(name: &str) -> Fixture {
    let dir = ServerDir::new(&format!("poimen-mcpc-{name}-"));
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let repo = repo.canonicalize().unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: None,
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    let server = Server::bind(config.clone()).unwrap();
    dir.serve(server);
    let client = Client::new(&config.socket);
    let space = client
        .create_space("work", &repo.display().to_string())
        .unwrap()
        .id;
    Fixture {
        _dir: dir,
        client,
        space,
    }
}

fn session<R>(f: &Fixture, body: impl FnOnce(&mut Session) -> R) -> R {
    let env = Env {
        terminal_id: None,
        home: None,
        confirm_wait: Duration::from_secs(30),
        events_dir: None,
    };
    with_session(&f.client, &env, body)
}

fn report(f: &Fixture, terminal: &str, seq: u64, status: AgentStatus) {
    f.client
        .request(
            "terminal.report_agent",
            json!({"terminal_id": terminal, "seq": seq, "status": status, "agent": "claude"}),
        )
        .unwrap();
}

/// A terminal with an agent that is working.
fn working(f: &Fixture, name: &str) -> String {
    let id = f
        .client
        .create_terminal(&TerminalCreate {
            space_id: f.space.clone(),
            name: Some(name.into()),
            command: Some(vec!["sh".into(), "-c".into(), "sleep 60".into()]),
            ..Default::default()
        })
        .unwrap()
        .id;
    report(f, &id, 1, AgentStatus::Working);
    id
}

fn tool(name: &str, arguments: Value) -> Value {
    json!({"name": name, "arguments": arguments})
}

fn waits(terminal: &str) -> [(&'static str, Value); 2] {
    [
        ("wait_agent", json!({"terminal": terminal, "timeout_s": 60})),
        (
            "wait_any",
            json!({"terminals": [terminal], "timeout_s": 60}),
        ),
    ]
}

fn subscribers(f: &Fixture) -> usize {
    f.client.ping().unwrap().clients.len()
}

/// Waits until the server counts `count` subscribers, at most for `limit`.
fn await_subscribers(f: &Fixture, count: usize, limit: Duration) {
    let deadline = Instant::now() + limit;
    while subscribers(f) != count {
        assert!(Instant::now() < deadline, "{} subscribers", subscribers(f));
        std::thread::yield_now();
    }
}

#[test]
fn other_requests_are_answered_while_a_wait_runs() {
    let f = fixture("others");
    let t = working(&f, "w");
    for (name, args) in waits(&t) {
        session(&f, |s| {
            s.send(1, "tools/call", tool(name, args));
            s.send(2, "server/discover", json!({}));
            assert_eq!(s.next_within(SECOND)["id"], 2, "{name}");
            // The legacy `ping`: no revision in `_meta`.
            s.write(&json!({"jsonrpc": "2.0", "id": 3, "method": "ping"}));
            assert_eq!(s.next_within(SECOND)["id"], 3, "{name}");
            s.send(4, "tools/call", tool("list_terminals", json!({})));
            let list = s.next_within(SECOND);
            assert_eq!(list["id"], 4, "{name}");
            assert!(list["result"]["structuredContent"]["terminals"].is_array());
        });
    }
}

#[test]
fn a_wait_answers_when_its_agent_is_done() {
    let f = fixture("done");
    let t = working(&f, "w");
    session(&f, |s| {
        s.send(1, "tools/call", tool("wait_agent", waits(&t)[0].1.clone()));
        await_subscribers(&f, 1, Duration::from_secs(10));
        report(&f, &t, 2, AgentStatus::Done);
        let answer = s.next();
        assert_eq!(answer["id"], 1, "{answer}");
        assert_eq!(answer["result"]["structuredContent"]["status"], "done");
    });
}

#[test]
fn an_open_stream_writes_while_a_wait_runs() {
    let f = fixture("stream");
    let (waited, watched) = (working(&f, "a"), working(&f, "b"));
    session(&f, |s| {
        s.send(
            1,
            "events/stream",
            json!({"name": "terminal.status", "arguments": {"terminals": [watched]}, "cursor": null}),
        );
        assert_eq!(s.next()["method"], "notifications/events/active");
        s.send(
            2,
            "tools/call",
            tool("wait_agent", waits(&waited)[0].1.clone()),
        );
        await_subscribers(&f, 2, Duration::from_secs(10));
        report(&f, &watched, 2, AgentStatus::Blocked);
        let event = s.next_within(SECOND);
        assert_eq!(event["method"], "notifications/events/event", "{event}");
        assert_eq!(event["params"]["data"]["status"], "blocked");
    });
}

#[test]
fn a_cancelled_wait_ends_without_an_answer_and_leaves_no_subscription() {
    let f = fixture("cancel");
    let t = working(&f, "w");
    for (seq, (name, args)) in [2, 4].into_iter().zip(waits(&t)) {
        session(&f, |s| {
            s.send(1, "tools/call", tool(name, args.clone()));
            await_subscribers(&f, 1, Duration::from_secs(10));
            // An unknown id is ignored.
            s.cancel(99);
            s.send(2, "server/discover", json!({}));
            assert_eq!(s.next_within(SECOND)["id"], 2);
            assert_eq!(subscribers(&f), 1, "{name}");

            s.cancel(1);
            await_subscribers(&f, 0, SECOND);
            s.send(3, "server/discover", json!({}));
            assert_eq!(s.next_within(SECOND)["id"], 3);

            // A second wait works.
            s.send(4, "tools/call", tool(name, args));
            await_subscribers(&f, 1, Duration::from_secs(10));
            report(&f, &t, seq, AgentStatus::Done);
            assert_eq!(s.next()["id"], 4, "{name}");
            assert_eq!(s.end_within(SECOND), Vec::<Value>::new(), "{name}");
        });
        report(&f, &t, seq + 1, AgentStatus::Working);
        await_subscribers(&f, 0, SECOND);
    }
}

#[test]
fn the_end_of_the_input_cancels_the_waits() {
    let f = fixture("eof");
    let t = working(&f, "w");
    for (name, args) in waits(&t) {
        session(&f, |s| {
            s.send(1, "tools/call", tool(name, args));
            await_subscribers(&f, 1, Duration::from_secs(10));
            assert_eq!(s.end_within(SECOND), Vec::<Value>::new(), "{name}");
        });
        await_subscribers(&f, 0, SECOND);
    }
}

#[test]
fn the_id_of_a_running_call_cannot_be_used_again() {
    let f = fixture("twice");
    let t = working(&f, "w");
    session(&f, |s| {
        s.send(1, "tools/call", tool("wait_agent", waits(&t)[0].1.clone()));
        s.send(1, "tools/call", tool("wait_agent", waits(&t)[0].1.clone()));
        let refused = s.next_within(SECOND);
        assert_eq!(refused["error"]["code"], -32600, "{refused}");
    });
}
