//! A pty host that starts slowly holds up its own terminal only: the others take input meanwhile,
//! and what is closed during the start leaves no host behind.
//!
//! The hosts are scripted fakes whose start waits for the test.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::io::{BufRead, BufReader, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::protocol::host::{
    ClientMessage, HostMessage, HostStart, Size, parse_client_line, to_line,
};
use poimen_client::protocol::{
    ErrorCode, Event, SpaceCreate, SplitDirection, TabSplit, TerminalCreate, TerminalStatus,
    TrustAnswer, decode_bytes,
};
use poimen_client::transport::{Conn, Listener};
use poimen_client::{Client, ClientError};
use poimen_server::{Config, PtyHost, Server};

const WAIT: Duration = Duration::from_secs(10);

/// While it is shut, a starting host waits.
#[derive(Clone, Default)]
struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl Gate {
    fn shut(&self) {
        *self.0.0.lock().unwrap() = true;
    }

    fn open(&self) {
        *self.0.0.lock().unwrap_or_else(|e| e.into_inner()) = false;
        self.0.1.notify_all();
    }

    fn pass(&self) {
        let shut = self.0.0.lock().unwrap();
        drop(self.0.1.wait_while(shut, |shut| *shut).unwrap());
    }
}

struct Fixture {
    /// Before `dir`, whose drop waits for the server.
    gate: OpenOnDrop,
    dir: ServerDir,
    client: Client,
    space: String,
    events: Receiver<Event>,
    said: Receiver<String>,
    down: Receiver<()>,
}

struct OpenOnDrop(Gate);

impl Drop for OpenOnDrop {
    fn drop(&mut self) {
        self.0.open();
    }
}

/// One connection of a host: greets, reports the input and the kill it gets. The child of the
/// command `ends` is over as soon as the server attached.
fn host_connection(conn: Conn, start: &HostStart, said: &Sender<String>) {
    let id = start.spawn.env["POIMEN_TERMINAL_ID"].clone();
    let send = |message: &HostMessage| {
        let _ = (&conn).write_all(&to_line(message));
    };
    send(&HostMessage::Hello {
        host_version: 1,
        version: "fake".into(),
        pid: 1,
        child_pid: None,
        size: Size { cols: 80, rows: 24 },
        endpoint: start.endpoint.clone(),
        seq: 0,
    });
    for line in BufReader::new(conn.clone()).lines().map_while(Result::ok) {
        match parse_client_line(&line) {
            Ok(ClientMessage::Attach { .. }) if start.spawn.argv == ["ends"] => {
                send(&HostMessage::Exit {
                    code: Some(7),
                    tree: None,
                });
                let _ = std::fs::remove_file(&start.endpoint);
            }
            Ok(ClientMessage::Input { bytes }) => {
                let text = String::from_utf8(decode_bytes(&bytes).unwrap()).unwrap();
                let _ = said.send(format!("{id} input {text}"));
            }
            Ok(ClientMessage::Kill) => {
                // Gone like a real host, so the test directory does not wait for it.
                let _ = std::fs::remove_file(&start.endpoint);
                send(&HostMessage::Exit {
                    code: None,
                    tree: None,
                });
                let _ = said.send(format!("{id} killed"));
            }
            _ => {}
        }
    }
}

fn fixture(name: &str) -> Fixture {
    let dir = ServerDir::new(&format!("ps-{name}-"));
    let gate = Gate::default();
    let (tx, said) = mpsc::channel();
    let (tx, passing) = (Mutex::new(tx), gate.clone());
    let pty_host = PtyHost::launch(move |start: &HostStart| {
        let tx = tx.lock().unwrap().clone();
        let _ = tx.send(format!("{} starts", start.spawn.env["POIMEN_TERMINAL_ID"]));
        passing.pass();
        let listener = Listener::bind(&start.endpoint).map_err(|e| e.to_string())?;
        let start = start.clone();
        thread::spawn(move || {
            while let Ok(conn) = listener.accept() {
                let (start, tx) = (start.clone(), tx.clone());
                thread::spawn(move || host_connection(conn, &start, &tx));
            }
        });
        Ok(())
    });
    let state = dir.join("state").join("server.json");
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        history_dir: state.with_file_name("history"),
        state_file: state,
        scrollback: 100,
        home: None,
        pty_host,
    };
    let server = Server::bind(config.clone()).unwrap();
    let (down_tx, down) = mpsc::channel();
    server.on_shutdown(move || {
        let _ = down_tx.send(());
    });
    dir.serve(server);
    let client = Client::new(&config.socket);
    let space = client
        .create_space("work", &dir.display().to_string())
        .unwrap()
        .id;
    let stream = client.subscribe().unwrap();
    let (tx, events) = mpsc::channel();
    thread::spawn(move || {
        for event in stream.flatten() {
            if tx.send(event).is_err() {
                return;
            }
        }
    });
    Fixture {
        gate: OpenOnDrop(gate),
        dir,
        client,
        space,
        events,
        said,
        down,
    }
}

fn command(space: &str, program: &str) -> TerminalCreate {
    TerminalCreate {
        space_id: space.into(),
        command: Some(vec![program.into()]),
        ..Default::default()
    }
}

impl Fixture {
    /// The next thing a host said.
    fn said(&self) -> String {
        self.said.recv_timeout(WAIT).expect("no host said anything")
    }

    /// A running terminal; its start is already read from `said`.
    fn running(&self) -> String {
        let id = self
            .client
            .create_terminal(&command(&self.space, "sh"))
            .unwrap()
            .id;
        assert_eq!(self.said(), format!("{id} starts"));
        id
    }

    /// Sends a request on a thread; its result comes once the gate is open.
    fn request<T: Send + 'static>(
        &self,
        f: impl FnOnce(Client) -> Result<T, ClientError> + Send + 'static,
    ) -> Receiver<Result<T, ClientError>> {
        let client = Client::new(self.client.socket());
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(f(client));
        });
        rx
    }

    /// The names of the events up to the first `last`.
    fn events_until(&self, last: &str) -> Vec<String> {
        let deadline = Instant::now() + WAIT;
        let mut names = Vec::new();
        while names.last().is_none_or(|n| n != last) {
            let left = deadline.saturating_duration_since(Instant::now());
            let Ok(event) = self.events.recv_timeout(left) else {
                panic!("no {last} after {names:?}");
            };
            let value = serde_json::to_value(&event).unwrap();
            names.push(value["event"].as_str().unwrap().to_owned());
        }
        names
    }
}

/// Input to `id` has to arrive while another host still starts.
fn assert_takes_input(f: &Fixture, id: &str) {
    let to = id.to_owned();
    let sent = f.request(move |c| c.input(&to, "ls\r"));
    sent.recv_timeout(WAIT)
        .expect("the input waits for the start of another terminal")
        .unwrap();
    assert_eq!(f.said(), format!("{id} input ls\r"));
}

fn code<T: std::fmt::Debug>(result: Result<T, ClientError>) -> ErrorCode {
    match result {
        Err(ClientError::Server { code, .. }) => code,
        other => panic!("expected a server error, got {other:?}"),
    }
}

#[test]
fn input_to_another_terminal_arrives_while_a_host_starts() {
    let f = fixture("input");
    let other = f.running();
    f.gate.0.shut();
    let slow = command(&f.space, "sh");
    let created = f.request(move |c| c.create_terminal(&slow));
    let slow = f.said().replace(" starts", "");

    assert_takes_input(&f, &other);
    let listed = f.client.list_terminals(None).unwrap();
    assert_eq!(listed.len(), 1, "listed before its host runs");

    f.gate.0.open();
    let terminal = created.recv_timeout(WAIT).unwrap().unwrap();
    assert_eq!(terminal.id, slow);
    assert_takes_input(&f, &slow);
}

#[test]
fn a_child_that_ends_at_once_is_reported_after_its_terminal_and_its_tab() {
    let f = fixture("ends");
    let id = f
        .client
        .create_terminal(&command(&f.space, "ends"))
        .unwrap()
        .id;
    assert_eq!(
        f.events_until("terminal.exited"),
        [
            "terminal.created",
            "tab.created",
            "space.changed",
            "terminal.exited"
        ]
    );
    let t = f.client.list_terminals(None).unwrap().remove(0);
    assert_eq!(
        (t.id, t.status, t.exit_code),
        (id, TerminalStatus::Exited, Some(7))
    );
}

#[test]
fn a_space_closed_during_a_start_ends_the_new_host() {
    let f = fixture("space");
    f.gate.0.shut();
    let slow = command(&f.space, "sh");
    let created = f.request(move |c| c.create_terminal(&slow));
    let id = f.said().replace(" starts", "");
    let space = f.space.clone();
    let closed = f.request(move |c| c.close_space(&space));
    closed
        .recv_timeout(WAIT)
        .expect("the close waits for the start")
        .unwrap();
    f.gate.0.open();

    assert_eq!(
        code(created.recv_timeout(WAIT).unwrap()),
        ErrorCode::NotFound
    );
    assert_eq!(f.said(), format!("{id} killed"));
    assert!(f.client.list_terminals(None).unwrap().is_empty());
    // Nothing of the terminal was announced.
    f.client.create_space("next", "/").unwrap();
    assert_eq!(
        f.events_until("space.created"),
        ["space.closed", "space.created"]
    );
}

#[test]
fn a_tab_closed_during_its_split_ends_the_new_host() {
    let f = fixture("tab");
    let first = f.running();
    let tab = f.client.list_layout().unwrap().tabs.remove(0).tab_id;
    f.gate.0.shut();
    let split = TabSplit {
        terminal_id: first.clone(),
        direction: SplitDirection::Right,
        ratio: None,
        cwd: None,
        name: None,
        command: None,
        env: Default::default(),
        started_by: None,
        worker_worktree: None,
    };
    let split = f.request(move |c| c.split(&split));
    let id = f.said().replace(" starts", "");
    let closed = f.request(move |c| c.close_tab(&tab));
    closed
        .recv_timeout(WAIT)
        .expect("the close waits for the start")
        .unwrap();
    assert_eq!(f.said(), format!("{first} killed"));
    f.gate.0.open();

    assert_eq!(code(split.recv_timeout(WAIT).unwrap()), ErrorCode::NotFound);
    assert_eq!(f.said(), format!("{id} killed"));
    assert!(f.client.list_terminals(None).unwrap().is_empty());
    assert!(f.client.list_layout().unwrap().tabs.is_empty());
}

#[test]
fn a_slow_layout_holds_up_no_terminal_and_closing_its_space_stops_it() {
    let f = fixture("layout");
    let other = f.running();
    let repo = f.dir.join("repo");
    std::fs::create_dir_all(repo.join(".poimen")).unwrap();
    std::fs::write(
        repo.join(".poimen").join("config.json"),
        r#"{"layout": {"panes": [
            {"name": "dev"},
            {"name": "logs", "split": {"from": "dev", "direction": "right"}}
        ]}}"#,
    )
    .unwrap();
    f.gate.0.shut();
    let params = SpaceCreate {
        trust: Some(TrustAnswer::Without),
        ..SpaceCreate::with_layout("built", repo.display().to_string())
    };
    let built = f.request(move |c| c.create_space_with(&params));
    let root = f.said().replace(" starts", "");
    assert_takes_input(&f, &other);

    let spaces = f.client.list_spaces().unwrap();
    let space = spaces.iter().find(|s| s.name == "built").unwrap();
    f.client.close_space(&space.id).unwrap();
    f.gate.0.open();
    assert_eq!(code(built.recv_timeout(WAIT).unwrap()), ErrorCode::NotFound);
    // The second pane is not started any more, and the space is closed once.
    assert_eq!(f.said(), format!("{root} killed"));
    f.client.create_space("next", "/").unwrap();
    let events = [
        f.events_until("space.closed"),
        f.events_until("space.created"),
    ];
    assert_eq!(events[1], ["space.created"], "{events:?}");
    let ids: Vec<_> = f.client.list_terminals(None).unwrap();
    assert_eq!(ids.len(), 1);
    assert_eq!(ids[0].id, other);
}

#[test]
fn a_shutdown_during_a_start_ends_the_new_host_too() {
    let f = fixture("shutdown");
    f.gate.0.shut();
    let slow = command(&f.space, "sh");
    let _created = f.request(move |c| c.create_terminal(&slow));
    let id = f.said().replace(" starts", "");
    f.client.shutdown().unwrap();
    // The host is ready only once the shutdown is under way.
    let log = f.dir.join("state").join("server.log");
    let deadline = Instant::now() + WAIT;
    while !std::fs::read_to_string(&log).is_ok_and(|l| l.contains("shutting down")) {
        assert!(Instant::now() < deadline, "the shutdown did not begin");
        thread::yield_now();
    }
    f.gate.0.open();
    f.down.recv_timeout(WAIT).unwrap();
    assert_eq!(f.said(), format!("{id} killed"));
}

#[test]
fn a_sandbox_that_reports_during_the_start_of_its_terminal_is_recorded() {
    let f = fixture("boxed");
    f.gate.0.shut();
    let slow = command(&f.space, "sh");
    let created = f.request(move |c| c.create_terminal(&slow));
    let id = f.said().replace(" starts", "");
    let report = serde_json::json!({
        "terminal_id": id, "profile": "worktree", "harness": "claude",
        "root": f.dir.display().to_string(),
    });
    let reported = f.request(move |c| c.request("terminal.report_sandbox", report));
    // A refusal comes at once.
    let early = reported.recv_timeout(Duration::from_millis(300));
    assert!(early.is_err(), "{early:?}");
    f.gate.0.open();
    created.recv_timeout(WAIT).unwrap().unwrap();
    let answer = reported.recv_timeout(WAIT).unwrap().unwrap();
    assert!(answer["socket"].is_string(), "{answer}");
}
