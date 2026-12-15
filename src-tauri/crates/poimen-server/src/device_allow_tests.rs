//! The closed list of a device connection (ADR 0037): a real server on a temp socket, a second
//! socket served as a device's beside it, the real client on both.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;

use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use poimen_client::{Client, ClientError};
use poimen_protocol::{ClientInfo, ClientKind, ErrorCode, Event, EventsSubscribe, TerminalCreate};
use serde_json::json;
use server_dir::ServerDir;

use super::{allows, shows};
use crate::{Config, PtyHost, Server};

/// The local client, the device's client, and the directory that ends the server.
struct Env {
    local: Client,
    device: Client,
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
            pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
        };
        let device_socket = dir.join("run").join("device.sock");
        let server = Server::bind(config.clone()).unwrap();
        server.serve_devices_at(&device_socket, "phone-1").unwrap();
        dir.serve(server);
        Self {
            local: Client::new(&config.socket),
            device: Client::new(&device_socket),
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
}
