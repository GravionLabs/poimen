//! The closed list of a device connection (ADR 0037): a real server on a temp socket, a second
//! socket served as a device's beside it, the real client on both.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use poimen_client::transport::{Conn, Listener};
use poimen_client::{Client, ClientError};
use poimen_protocol::{ClientInfo, ClientKind, ErrorCode, Event, EventsSubscribe, TerminalCreate};
use serde_json::{Value, json};

use super::{allows, shows};
use crate::test_dir::server_dir::ServerDir;
use crate::{Config, Server, Shared, lock};

/// The local client, the device's client, and the directory that ends the server.
struct Env {
    local: Client,
    device: Client,
    shared: Arc<Shared>,
    dir: ServerDir,
}

impl Env {
    fn start(name: &str) -> Self {
        let dir = ServerDir::new(&format!("poimen-device-{name}-"));
        let config = Config {
            socket: dir.join("run").join("server.sock"),
            state_file: dir.join("state").join("server.json"),
            history_dir: dir.join("state").join("history"),
            scrollback: 1000,
            home: None,
            pty_host: crate::test_dir::server_dir::pty_host(&dir),
        };
        let device_socket = dir.join("run").join("device.sock");
        let server = Server::bind(config.clone()).unwrap();
        server.serve_devices_at(&device_socket, "phone-1").unwrap();
        let shared = Arc::clone(&server.shared);
        dir.serve(server);
        Self {
            local: Client::new(&config.socket),
            device: Client::new(&device_socket),
            shared,
            dir,
        }
    }

    fn work(&self) -> String {
        let work: PathBuf = self.dir.join("work");
        std::fs::create_dir_all(&work).unwrap();
        work.display().to_string()
    }
}

fn refused(result: Result<serde_json::Value, ClientError>) -> bool {
    matches!(
        result,
        Err(ClientError::Server {
            code: ErrorCode::NotAllowed,
            ..
        })
    )
}

#[test]
fn a_device_is_refused_input_attach_starts_and_unknown_methods() {
    let env = Env::start("refused");
    let space = env.local.create_space("s", &env.work()).unwrap();
    let terminal = env
        .local
        .create_terminal(&TerminalCreate {
            space_id: space.id.clone(),
            command: Some(vec![if cfg!(windows) { "cmd.exe" } else { "sh" }.into()]),
            ..Default::default()
        })
        .unwrap();
    let id = &terminal.id;
    let denied = [
        (
            "terminal.attach",
            json!({ "terminal_id": id, "mode": "control" }),
        ),
        (
            "terminal.input",
            json!({ "terminal_id": id, "data": "rm -rf ~\n" }),
        ),
        ("terminal.create", json!({ "space_id": space.id })),
        ("terminal.close", json!({ "terminal_id": id })),
        ("terminal.verify", json!({ "terminal_id": id })),
        ("space.create", json!({ "name": "x", "cwd": env.work() })),
        (
            "agent.confirm_answer",
            json!({ "id": "c1", "approved": true }),
        ),
        (
            "agent.grant_answer",
            json!({ "id": "g1", "approved": true }),
        ),
        ("file.write", json!({ "path": "/tmp/x", "content": "" })),
        ("server.shutdown", json!({})),
        ("pr_watch.set", json!({ "space_id": space.id, "number": 1 })),
        ("pr_watch.list", json!({})),
        ("pr_watch.ack", json!({ "up_to": 1 })),
        ("device.revoke", json!({ "device_id": "phone-1" })),
        ("no.such_method", json!({})),
    ];
    for (method, params) in denied {
        assert!(
            refused(env.device.request(method, params)),
            "{method} must be not_allowed"
        );
    }
    // Nothing of it happened: the terminal and the server are still there, no space was added.
    assert_eq!(env.local.list_terminals(None).unwrap().len(), 1);
    assert_eq!(env.local.list_spaces().unwrap().len(), 1);
}

#[test]
fn a_device_gets_the_listed_reads() {
    let env = Env::start("reads");
    env.local.create_space("s", &env.work()).unwrap();
    assert!(env.device.ping().is_ok());
    assert_eq!(env.device.list_spaces().unwrap().len(), 1);
    assert!(env.device.list_terminals(None).unwrap().is_empty());
}

#[test]
fn the_terminal_list_of_a_device_leaves_the_verify_out() {
    let env = Env::start("verify");
    let space = env.local.create_space("s", &env.work()).unwrap();
    env.local
        .create_terminal(&TerminalCreate {
            space_id: space.id,
            command: Some(vec![if cfg!(windows) { "cmd.exe" } else { "sh" }.into()]),
            ..Default::default()
        })
        .unwrap();
    let verify = serde_json::from_value(json!({
        "status": "failed",
        "command": "make",
        "tail": ["SCREEN-SECRET"],
        "started_at": 0,
        "timeout_ms": 1,
    }))
    .unwrap();
    lock(&env.shared.inner).terminals[0].info.verify = Some(verify);
    assert!(env.local.list_terminals(None).unwrap()[0].verify.is_some());
    assert!(env.device.list_terminals(None).unwrap()[0].verify.is_none());
}

#[test]
fn a_renamed_terminal_reaches_a_device_without_its_verify() {
    let env = Env::start("verify-event");
    let space = env.local.create_space("s", &env.work()).unwrap();
    let terminal = env
        .local
        .create_terminal(&TerminalCreate {
            space_id: space.id,
            command: Some(vec![if cfg!(windows) { "cmd.exe" } else { "sh" }.into()]),
            ..Default::default()
        })
        .unwrap();
    let verify = serde_json::from_value(json!({
        "status": "failed",
        "command": "make",
        "tail": ["SCREEN-SECRET"],
        "started_at": 0,
        "timeout_ms": 1,
    }))
    .unwrap();
    lock(&env.shared.inner).terminals[0].info.verify = Some(verify);
    let events = env
        .device
        .subscribe_with(EventsSubscribe::default())
        .unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for event in events.flatten() {
            if tx.send(event).is_err() {
                return;
            }
        }
    });
    env.local
        .request(
            "terminal.rename",
            json!({ "terminal_id": terminal.id, "name": "renamed" }),
        )
        .unwrap();
    let renamed = loop {
        let event = rx
            .recv_timeout(Duration::from_secs(20))
            .expect("terminal.renamed in time");
        if let Event::TerminalRenamed { terminal } = event {
            break terminal;
        }
    };
    assert_eq!(renamed.name, "renamed");
    assert!(renamed.verify.is_none(), "{:?}", renamed.verify);
}

#[test]
fn a_device_may_prompt_an_agent() {
    let env = Env::start("prompt");
    let space = env.local.create_space("s", &env.work()).unwrap();
    let terminal = env
        .local
        .create_terminal(&TerminalCreate {
            space_id: space.id,
            command: Some(vec![if cfg!(windows) { "cmd.exe" } else { "sh" }.into()]),
            ..Default::default()
        })
        .unwrap();
    // It reaches the request: the terminal has no agent, so nothing is typed.
    let answer = env
        .device
        .request(
            "agent.prompt",
            json!({ "terminal_id": terminal.id, "text": "hello" }),
        )
        .unwrap();
    assert_eq!(answer, json!({ "sent": false, "refused": "no_agent" }));
}

/// A terminal of the local client whose agent is blocked on a question of `kind`; its id and
/// the question's.
fn blocked_on(env: &Env, kind: &str, choices: &[&str]) -> (String, String) {
    let space = env.local.create_space("s", &env.work()).unwrap();
    let terminal = env
        .local
        .create_terminal(&TerminalCreate {
            space_id: space.id,
            command: Some(vec![if cfg!(windows) { "cmd.exe" } else { "sh" }.into()]),
            ..Default::default()
        })
        .unwrap();
    let question = json!({"kind": kind, "text": "Q?", "choices": choices});
    env.local
        .request(
            "terminal.report_agent",
            json!({"terminal_id": terminal.id, "seq": 1, "status": "blocked",
                   "agent": "claude", "question": question}),
        )
        .unwrap();
    let listed = env.device.list_terminals(None).unwrap();
    let id = listed[0]
        .agent
        .as_ref()
        .unwrap()
        .question
        .as_ref()
        .unwrap()
        .id
        .clone();
    (terminal.id, id)
}

fn answer(env: &Env, terminal: &str, question: &str, choice: &str) -> Result<Value, ClientError> {
    env.device.request(
        "agent.answer",
        json!({"terminal_id": terminal, "question_id": question, "choice": choice}),
    )
}

#[test]
fn a_device_may_answer_a_question_of_the_agent() {
    let env = Env::start("answer");
    let (terminal, question) = blocked_on(&env, "question", &["Red", "Green"]);
    // Past the device's rights; the shell does not show the dialog, so the answer goes no
    // further (`tests/it/agent_answer.rs` draws one).
    assert_eq!(
        answer(&env, &terminal, &question, "Green").unwrap(),
        not_on_screen()
    );
}

/// The result of an answer whose dialog the screen does not show.
fn not_on_screen() -> Value {
    json!({ "answered": false, "refused": "stale" })
}

#[test]
fn a_permission_request_needs_allow_approvals_on_the_device() {
    let env = Env::start("approve");
    let (terminal, question) = blocked_on(&env, "permission", &["allow once", "deny"]);
    for choice in ["allow once", "deny"] {
        assert!(
            refused(answer(&env, &terminal, &question, choice)),
            "{choice}"
        );
    }
    let device = &env.local.request("device.list", json!({})).unwrap()["devices"][0]["id"];
    env.local
        .request("device.set", json!({"id": device, "allow_approvals": true}))
        .unwrap();
    assert_eq!(
        answer(&env, &terminal, &question, "deny").unwrap(),
        not_on_screen()
    );
}

#[test]
fn a_local_connection_keeps_every_method() {
    let env = Env::start("local");
    // An unknown method stays unknown_method on the local socket.
    assert!(matches!(
        env.local.request("no.such_method", json!({})),
        Err(ClientError::Server {
            code: ErrorCode::UnknownMethod,
            ..
        })
    ));
    let space = env.local.create_space("s", &env.work()).unwrap();
    assert_eq!(env.local.list_spaces().unwrap()[0].id, space.id);
}

#[test]
fn a_device_subscription_gets_status_and_space_events_only() {
    let env = Env::start("events");
    // It claims to be the app that answers confirmations and follows runs: a device is neither.
    let events = env
        .device
        .subscribe_with(EventsSubscribe {
            client: Some(ClientInfo {
                kind: ClientKind::App,
                pid: std::process::id(),
            }),
            run_events: true,
            confirms: true,
        })
        .unwrap();
    assert!(!env.local.ping().unwrap().clients.contains(&ClientKind::App));
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for event in events.flatten() {
            if tx.send(event).is_err() {
                return;
            }
        }
    });
    let space = env.local.create_space("s", &env.work()).unwrap();
    let terminal = env
        .local
        .create_terminal(&TerminalCreate {
            space_id: space.id,
            command: Some(vec![if cfg!(windows) { "cmd.exe" } else { "sh" }.into()]),
            ..Default::default()
        })
        .unwrap();
    // An event a device must not get, published to every subscriber, then the end.
    env.local
        .request(
            "terminal.report_tokens",
            json!({ "terminal_id": terminal.id, "tokens": { "k": "v" }, "source": "test" }),
        )
        .unwrap();
    env.local.close_terminal(&terminal.id).unwrap();
    let mut seen = Vec::new();
    loop {
        let event = rx
            .recv_timeout(Duration::from_secs(20))
            .unwrap_or_else(|e| panic!("terminal.closed in time ({e}); got {seen:?}"));
        assert!(shows(&event), "a device got {event:?}");
        let closed = matches!(event, Event::TerminalClosed { .. });
        seen.push(event);
        if closed {
            break;
        }
    }
    assert!(matches!(seen[0], Event::SpaceCreated { .. }), "{seen:?}");
    assert!(
        seen.iter()
            .any(|e| matches!(e, Event::TerminalCreated { .. }))
    );
}

#[test]
fn the_list_holds_only_reads_and_no_terminal_output() {
    for method in ["ping", "space.list", "terminal.list", "events.subscribe"] {
        assert!(allows(method), "{method}");
    }
    for method in [
        "terminal.attach",
        "terminal.input",
        "terminal.resize",
        "terminal.create",
        "space.create",
        "server.set_colors",
        "agent.grant_request",
        "agent.confirm_answer",
        "file.write",
        "device.revoke",
        "pr_watch.set",
        "pr_watch.list",
        "pr_watch.ack",
        "",
    ] {
        assert!(!allows(method), "{method}");
    }
    let output = Event::TerminalOutput {
        terminal_id: "t1".into(),
        seq: 0,
        data: String::new(),
    };
    assert!(!shows(&output));
    // The command and screen lines of a verify are not for a device.
    let verify = serde_json::from_value(
        json!({"status": "running", "command": "make", "started_at": 0, "timeout_ms": 1}),
    )
    .unwrap();
    assert!(!shows(&Event::TerminalVerifyChanged {
        terminal_id: "t1".into(),
        verify,
    }));
}

/// The next line on a raw device connection.
fn line(conn: &Conn) -> Value {
    let mut text = String::new();
    let read = BufReader::new(conn).read_line(&mut text).unwrap();
    assert!(read > 0, "the connection ended");
    serde_json::from_str(&text).unwrap()
}

#[test]
fn a_device_line_without_an_end_closes_the_connection() {
    let env = Env::start("endless");
    let conn = Conn::connect(&env.dir.join("run").join("device.sock")).unwrap();
    conn.set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let writer = conn.clone();
    let sent = thread::spawn(move || {
        let chunk = [b'x'; 64 * 1024];
        // Far over the limit; ends early once the server closed the connection.
        (0..256).all(|_| (&writer).write_all(&chunk).is_ok())
    });
    assert_eq!(line(&conn)["error"]["code"], "invalid_request");
    assert!(!sent.join().unwrap(), "the server read all of it");
    // The server serves the others as before.
    assert!(env.device.ping().is_ok());
}

#[test]
fn a_revoke_ends_the_events_of_a_device_connection_without_a_shutdown() {
    // Served without a shutdown, like a named pipe: what ends its events is the server's check.
    let dir = ServerDir::new("poimen-revoke-");
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: None,
        pty_host: crate::test_dir::server_dir::pty_host(&dir),
    };
    let server = Server::bind(config.clone()).unwrap();
    let link = server.devices();
    dir.serve(server);
    let local = Client::new(&config.socket);
    let key = poimen_link::StaticKey::generate().unwrap();
    let phone = link.pair("phone", key.public()).unwrap();
    let socket = dir.join("run").join("device.sock");
    let listener = Listener::bind(&socket).unwrap();
    let conn = Conn::connect(&socket).unwrap();
    // The safety net of the reads below (Unix; named pipes have no timeouts).
    conn.set_read_timeout(Some(std::time::Duration::from_secs(10)))
        .unwrap();
    link.serve_without_shutdown(&phone.id, listener.accept().unwrap())
        .unwrap_or_else(|(_, m)| panic!("{m}"));
    (&conn)
        .write_all(b"{\"id\":\"1\",\"method\":\"events.subscribe\",\"params\":{}}\n")
        .unwrap();
    assert_eq!(line(&conn)["result"], json!({ "subscribed": true }));
    let work = dir.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let cwd = work.display().to_string();
    local.create_space("before", &cwd).unwrap();
    assert_eq!(line(&conn)["event"], json!("space.created"));

    local
        .request("device.revoke", json!({ "id": phone.id }))
        .unwrap();
    local.create_space("after", &cwd).unwrap();

    // The space created after the revoke never comes: the last line says why the events end.
    let last = line(&conn);
    assert_eq!(last["error"]["code"], json!("not_allowed"), "{last}");
    assert_eq!(last["id"], Value::Null, "{last}");
}
