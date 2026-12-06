//! Agent and run events over the MCP Events extension (#1302): `events/list`, `events/poll` and
//! `events/stream` of `poimen mcp` against an in-process poimen-server, through the stdio JSON-RPC
//! of `serve_with`. Unix-only.
#![cfg(unix)]

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::io::{BufReader, Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use poimen_client::Client;
use poimen_client::protocol::{AgentStatus, TerminalCreate};
use poimen_console::mcp::{self, Env};
use poimen_server::{Config, PtyHost, Server};
use serde_json::{Value, json};

const META: &str = "io.modelcontextprotocol/protocolVersion";
const SUB: &str = "io.modelcontextprotocol/subscriptionId";
const WAIT: Duration = Duration::from_secs(20);

struct Fixture {
    dir: ServerDir,
    client: Client,
    space: String,
}

fn fixture(name: &str) -> Fixture {
    let dir = ServerDir::new(&format!("poimen-mcpe-{name}-"));
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let repo = repo.canonicalize().unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir
            .join("state")
            .join("server.json")
            .with_file_name("history"),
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
    Fixture { dir, client, space }
}

fn env(f: &Fixture) -> Env<'static> {
    Env {
        terminal_id: None,
        home: None,
        confirm_wait: Duration::from_secs(30),
        events_dir: Some(events_dir(f)),
    }
}

fn events_dir(f: &Fixture) -> PathBuf {
    let dir = f.dir.join("events");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn record(run: &str, seq: u32, kind: &str, extra: Value) -> Value {
    let mut v = json!({"v": 1, "seq": seq, "ts": poimen_protocol::files::utc_now(), "run": run,
        "type": kind, "tone": "info"});
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

fn append(dir: &Path, run: &str, records: &[Value]) {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(format!("{run}.jsonl")))
        .unwrap();
    for r in records {
        writeln!(file, "{r}").unwrap();
    }
}

fn write_run(dir: &Path, run: &str, records: &[Value]) {
    let _ = std::fs::remove_file(dir.join(format!("{run}.jsonl")));
    append(dir, run, records);
}

fn started(run: &str) -> Value {
    record(
        run,
        1,
        "run.started",
        json!({"origin": {"repo": "o/r", "branch": "main", "host": "box"}}),
    )
}

/// One request, one answer, as a fresh process would give it.
fn rpc(f: &Fixture, method: &str, params: Value) -> Value {
    let mut params = params;
    params["_meta"] = json!({META: "2026-07-28"});
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let mut out = Vec::new();
    mcp::serve_with(
        &f.client,
        &env(f),
        Cursor::new(format!("{msg}\n")),
        &mut out,
    )
    .unwrap();
    let line = String::from_utf8(out).unwrap();
    serde_json::from_str(line.lines().next().unwrap()).unwrap()
}

fn poll(f: &Fixture, name: &str, arguments: Value, cursor: Value) -> Value {
    rpc(
        f,
        "events/poll",
        json!({"name": name, "arguments": arguments, "cursor": cursor}),
    )
}

/// A line-per-message output that a test reads while the server runs.
struct Lines {
    tx: Sender<Value>,
    buf: Vec<u8>,
}

impl Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(bytes);
        while let Some(at) = self.buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=at).collect();
            let _ = self.tx.send(serde_json::from_slice(&line).unwrap());
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A running `poimen mcp` with its input and output.
struct Session {
    input: std::io::PipeWriter,
    output: Receiver<Value>,
}

impl Session {
    fn send(&mut self, id: u64, method: &str, params: Value) {
        let mut params = params;
        params["_meta"] = json!({META: "2026-07-28"});
        let msg = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(self.input, "{msg}").unwrap();
    }

    fn cancel(&mut self, id: u64) {
        let msg = json!({"jsonrpc": "2.0", "method": "notifications/cancelled",
            "params": {"requestId": id}});
        writeln!(self.input, "{msg}").unwrap();
    }

    fn next(&self) -> Value {
        self.output.recv_timeout(WAIT).expect("a message")
    }

    /// The next message with this method, heartbeats and others skipped.
    fn next_of(&self, method: &str) -> Value {
        loop {
            let m = self.next();
            if m["method"] == method {
                return m;
            }
        }
    }
}

fn with_session<R>(f: &Fixture, body: impl FnOnce(&mut Session) -> R) -> R {
    let (read, write) = std::io::pipe().unwrap();
    let (tx, rx) = mpsc::channel();
    let env = env(f);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut out = Lines {
                tx,
                buf: Vec::new(),
            };
            mcp::serve_with(&f.client, &env, BufReader::new(read), &mut out).unwrap();
        });
        let mut s = Session {
            input: write,
            output: rx,
        };
        let r = body(&mut s);
        drop(s);
        r
    })
}

fn stream_params(name: &str, arguments: Value, cursor: Value) -> Value {
    json!({"name": name, "arguments": arguments, "cursor": cursor, "heartbeatMs": 100})
}

fn terminal(f: &Fixture, name: &str) -> String {
    f.client
        .create_terminal(&TerminalCreate {
            space_id: f.space.clone(),
            name: Some(name.into()),
            command: Some(vec!["sh".into(), "-c".into(), "sleep 60".into()]),
            ..Default::default()
        })
        .unwrap()
        .id
}

fn agent_status(f: &Fixture, terminal: &str, seq: u64, status: AgentStatus) {
    f.client
        .request(
            "terminal.report_agent",
            json!({"terminal_id": terminal, "seq": seq, "status": status, "agent": "claude"}),
        )
        .unwrap();
}

#[test]
fn discover_declares_the_extension_and_list_names_the_three_events() {
    let f = fixture("list");
    let d = rpc(&f, "server/discover", json!({}));
    assert_eq!(
        d["result"]["capabilities"]["extensions"]["io.modelcontextprotocol/events"],
        json!({"listChanged": false})
    );
    let r = rpc(&f, "events/list", json!({}));
    let events = r["result"]["events"].as_array().unwrap();
    let names: Vec<_> = events.iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["terminal.status", "run.event", "attention"]);
    assert_eq!(r["result"]["resultType"], "complete");
    for e in events {
        let delivery = e["delivery"].as_array().unwrap();
        assert!(!delivery.iter().any(|d| d == "webhook"), "{e}");
        assert!(delivery.iter().any(|d| d == "push"), "{e}");
        assert!(e["inputSchema"].is_object() && e["payloadSchema"].is_object());
    }
    assert_eq!(events[1]["delivery"], json!(["push", "poll"]));
}

#[test]
fn poll_from_now_then_resumes_from_the_cursor() {
    let f = fixture("poll");
    let dir = events_dir(&f);
    write_run(
        &dir,
        "r1",
        &[started("r1"), record("r1", 2, "progress", json!({}))],
    );
    let first = poll(&f, "run.event", json!({"run": "r1"}), Value::Null);
    let r = &first["result"];
    assert_eq!(r["events"], json!([]), "{first}");
    assert_eq!(r["cursor"], "r1:2");
    assert_eq!(r["truncated"], false);
    assert_eq!(r["hasMore"], false);

    append(
        &dir,
        "r1",
        &[
            record("r1", 3, "progress", json!({})),
            record("r1", 4, "step.started", json!({})),
        ],
    );
    let next = poll(&f, "run.event", json!({"run": "r1"}), json!("r1:2"));
    let r = &next["result"];
    let seqs: Vec<_> = r["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["data"]["seq"].clone())
        .collect();
    assert_eq!(seqs, [json!(3), json!(4)], "{next}");
    assert_eq!(r["events"][0]["name"], "run.event");
    assert_eq!(r["events"][0]["eventId"], "r1:3");
    assert_eq!(r["cursor"], "r1:4");

    let types = poll(
        &f,
        "run.event",
        json!({"run": "r1", "types": ["step.started"]}),
        json!("r1:2"),
    );
    assert_eq!(
        types["result"]["events"].as_array().unwrap().len(),
        1,
        "{types}"
    );

    let capped = rpc(
        &f,
        "events/poll",
        json!({"name": "run.event", "arguments": {"run": "r1"}, "cursor": "r1:1", "maxEvents": 2}),
    );
    assert_eq!(capped["result"]["hasMore"], true, "{capped}");
    assert_eq!(capped["result"]["cursor"], "r1:3");
}

#[test]
fn a_cursor_older_than_the_file_is_truncated() {
    let f = fixture("trunc");
    let dir = events_dir(&f);
    // The file starts at seq 5: what came before is no longer kept.
    write_run(
        &dir,
        "r2",
        &[
            record("r2", 5, "progress", json!({})),
            record("r2", 6, "progress", json!({})),
        ],
    );
    let r = poll(&f, "run.event", json!({"run": "r2"}), json!("r2:1"));
    assert_eq!(r["result"]["truncated"], true, "{r}");
    assert_eq!(r["result"]["events"].as_array().unwrap().len(), 2);
    assert_eq!(r["result"]["cursor"], "r2:6");
    // A cursor past the end (the file was replaced) is a gap too.
    let past = poll(&f, "run.event", json!({"run": "r2"}), json!("r2:99"));
    assert_eq!(past["result"]["truncated"], true, "{past}");
    assert_eq!(past["result"]["cursor"], "r2:6");
}

#[test]
fn poll_errors_are_json_rpc_errors() {
    let f = fixture("errors");
    events_dir(&f);
    let unknown = poll(&f, "nope", json!({}), Value::Null);
    assert_eq!(unknown["error"]["code"], -32023, "{unknown}");
    let no_run = poll(&f, "run.event", json!({"run": "missing"}), Value::Null);
    assert_eq!(no_run["error"]["code"], -32023, "{no_run}");
    let bad = poll(&f, "run.event", json!({}), Value::Null);
    assert_eq!(bad["error"]["code"], -32602, "{bad}");
    write_run(&events_dir(&f), "r3", &[started("r3")]);
    let other = poll(&f, "run.event", json!({"run": "r3"}), json!("other:1"));
    assert_eq!(other["error"]["code"], -32602, "{other}");
    let push_only = poll(
        &f,
        "terminal.status",
        json!({"space": f.space}),
        Value::Null,
    );
    assert_eq!(push_only["error"]["code"], -32026, "{push_only}");
}

#[test]
fn attention_of_a_run_is_polled() {
    let f = fixture("attention");
    let dir = events_dir(&f);
    write_run(
        &dir,
        "r4",
        &[
            started("r4"),
            record(
                "r4",
                2,
                "attention",
                json!({"id": "a1", "reason": "review", "text": "look", "needsYou": true}),
            ),
        ],
    );
    let r = poll(&f, "attention", json!({"run": "r4"}), json!("r4:0"));
    let e = &r["result"]["events"][0];
    assert_eq!(e["name"], "attention", "{r}");
    assert_eq!(e["data"]["text"], "look");
    assert_eq!(e["data"]["run"], "r4");
    assert_eq!(r["result"]["events"].as_array().unwrap().len(), 1);
}

#[test]
fn stream_replays_from_a_cursor_and_pushes_new_records() {
    let f = fixture("stream-run");
    let dir = events_dir(&f);
    write_run(
        &dir,
        "r5",
        &[started("r5"), record("r5", 2, "progress", json!({}))],
    );
    with_session(&f, |s| {
        s.send(
            7,
            "events/stream",
            stream_params("run.event", json!({"run": "r5"}), json!("r5:1")),
        );
        let active = s.next();
        assert_eq!(active["method"], "notifications/events/active", "{active}");
        assert_eq!(active["params"]["cursor"], "r5:1");
        assert_eq!(active["params"]["truncated"], false);
        assert_eq!(active["params"]["heartbeatMs"], 100);
        assert_eq!(active["params"]["_meta"][SUB], 7);
        let replay = s.next();
        assert_eq!(replay["method"], "notifications/events/event", "{replay}");
        assert_eq!(replay["params"]["data"]["seq"], 2);
        assert_eq!(replay["params"]["cursor"], "r5:2");

        append(&dir, "r5", &[record("r5", 3, "progress", json!({}))]);
        let live = s.next_of("notifications/events/event");
        assert_eq!(live["params"]["data"]["seq"], 3, "{live}");
        assert_eq!(live["params"]["name"], "run.event");
        let beat = s.next_of("notifications/events/heartbeat");
        assert_eq!(beat["params"]["cursor"], "r5:3");

        s.cancel(7);
        loop {
            let m = s.next();
            if m["id"] == 7 {
                assert_eq!(m["result"]["resultType"], "complete");
                assert_eq!(m["result"]["_meta"][SUB], 7);
                break;
            }
        }
    });
}

#[test]
fn stream_from_a_cursor_older_than_the_file_says_truncated() {
    let f = fixture("stream-trunc");
    let dir = events_dir(&f);
    write_run(&dir, "r6", &[record("r6", 4, "progress", json!({}))]);
    with_session(&f, |s| {
        s.send(
            1,
            "events/stream",
            stream_params("run.event", json!({"run": "r6"}), json!("r6:1")),
        );
        let active = s.next();
        assert_eq!(active["params"]["truncated"], true, "{active}");
        assert_eq!(active["params"]["cursor"], "r6:1");
        let e = s.next_of("notifications/events/event");
        assert_eq!(e["params"]["data"]["seq"], 4);
    });
}

#[test]
fn stream_of_an_invalid_subscription_is_an_error_and_opens_nothing() {
    let f = fixture("stream-bad");
    with_session(&f, |s| {
        s.send(
            1,
            "events/stream",
            stream_params("run.event", json!({"run": "missing"}), Value::Null),
        );
        let e = s.next();
        assert_eq!(e["id"], 1);
        assert_eq!(e["error"]["code"], -32023, "{e}");
        s.send(
            2,
            "events/stream",
            stream_params("terminal.status", json!({}), Value::Null),
        );
        assert_eq!(s.next()["error"]["code"], -32602);
    });
}

#[test]
fn stream_of_terminals_pushes_status_changes_from_now() {
    let f = fixture("stream-terminal");
    let t = terminal(&f, "w");
    agent_status(&f, &t, 1, AgentStatus::Working);
    with_session(&f, |s| {
        s.send(
            3,
            "events/stream",
            stream_params("terminal.status", json!({"terminals": [t]}), Value::Null),
        );
        let active = s.next();
        assert_eq!(active["params"]["cursor"], Value::Null, "{active}");
        // Nothing of the state before the subscription is replayed.
        agent_status(&f, &t, 2, AgentStatus::Blocked);
        let e = s.next_of("notifications/events/event");
        assert_eq!(e["params"]["name"], "terminal.status", "{e}");
        assert_eq!(e["params"]["data"]["terminal"], json!(t));
        assert_eq!(e["params"]["data"]["status"], "blocked");
        assert_eq!(e["params"]["cursor"], Value::Null);
        assert_eq!(e["params"]["_meta"][SUB], 3);
    });
}

#[test]
fn attention_of_a_space_pushes_only_blocked_agents() {
    let f = fixture("stream-attention");
    let t = terminal(&f, "w");
    agent_status(&f, &t, 1, AgentStatus::Working);
    with_session(&f, |s| {
        s.send(
            4,
            "events/stream",
            stream_params("attention", json!({"space": f.space}), Value::Null),
        );
        assert_eq!(s.next()["method"], "notifications/events/active");
        agent_status(&f, &t, 2, AgentStatus::Done);
        agent_status(&f, &t, 3, AgentStatus::Blocked);
        let e = s.next_of("notifications/events/event");
        assert_eq!(e["params"]["name"], "attention", "{e}");
        assert_eq!(e["params"]["data"]["status"], "blocked");
    });
}
