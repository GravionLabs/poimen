//! `terminal.list` and `terminal.resize` against a real server whose process and port readers, or
//! writes of `server.json`, block or fail: a real server on a temp socket, the real client.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_protocol::{Event, TerminalCreate};

use super::{Readers, Table, parse};
use crate::test_dir::server_dir::ServerDir;
use crate::{Config, Dependencies, ProcessReaders, Server, Shared, lock, ports};

/// The safety net of every wait.
const END: Duration = Duration::from_secs(20);

struct Env {
    client: Client,
    shared: Arc<Shared>,
    terminal: String,
    dir: ServerDir,
}

/// A server with one running shell.
fn start(name: &str, readers: Option<Arc<dyn Readers>>) -> Env {
    let dir = ServerDir::new(&format!("pl-{name}-"));
    std::fs::create_dir_all(dir.join("work")).unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: None,
        pty_host: crate::test_dir::server_dir::pty_host(&dir),
    };
    let mut dependencies = Dependencies::default();
    if let Some(readers) = readers {
        dependencies.readers = ProcessReaders(readers);
    }
    let server = Server::bind_with(config.clone(), dependencies).unwrap();
    let shared = Arc::clone(&server.shared);
    dir.serve(server);
    let client = Client::new(&config.socket);
    let work = dir.join("work").display().to_string();
    let space = client.create_space("s", &work).unwrap();
    let terminal = client
        .create_terminal(&TerminalCreate {
            space_id: space.id,
            command: Some(vec![if cfg!(windows) { "cmd.exe" } else { "sh" }.into()]),
            ..Default::default()
        })
        .unwrap()
        .id;
    Env {
        client,
        shared,
        terminal,
        dir,
    }
}

/// Runs `request` on a thread of its own and fails when it does not answer.
fn answers(what: &str, client: &Client, request: impl FnOnce(&Client) + Send + 'static) {
    let (tx, rx) = mpsc::channel();
    let client = client.clone();
    thread::spawn(move || {
        request(&client);
        let _ = tx.send(());
    });
    rx.recv_timeout(END)
        .unwrap_or_else(|_| panic!("{what} waits"));
}

/// Readers of which one blocks: it says so and waits to be released.
struct Blocking {
    ports: bool,
    started: Sender<()>,
    release: Mutex<Receiver<()>>,
}

impl Blocking {
    fn block(&self) {
        let _ = self.started.send(());
        let _ = lock(&self.release).recv_timeout(END * 3);
    }
}

impl Readers for Blocking {
    fn table(&self) -> Option<Table> {
        if !self.ports {
            self.block();
        }
        None
    }

    fn ports(&self, _roots: &[u32]) -> Option<ports::Ports> {
        if self.ports {
            self.block();
        }
        None
    }
}

fn input_is_served_while_the_read_blocks(name: &str, ports: bool) {
    let (started_tx, started) = mpsc::channel();
    let (release, release_rx) = mpsc::channel();
    let env = start(
        name,
        Some(Arc::new(Blocking {
            ports,
            started: started_tx,
            release: Mutex::new(release_rx),
        })),
    );
    let lister = env.client.clone();
    let list = thread::spawn(move || lister.list_terminals(None).unwrap().len());
    started.recv_timeout(END).expect("the list reads nothing");
    let id = env.terminal.clone();
    answers("input", &env.client, move |c| c.input(&id, "\n").unwrap());
    let id = env.terminal.clone();
    answers("resize", &env.client, move |c| {
        c.resize(&id, 90, 20).unwrap()
    });
    release.send(()).unwrap();
    assert_eq!(list.join().unwrap(), 1);
}

#[test]
fn input_is_served_while_the_process_read_blocks() {
    input_is_served_while_the_read_blocks("table", false);
}

#[test]
fn input_is_served_while_the_port_read_blocks() {
    input_is_served_while_the_read_blocks("ports", true);
}

/// Every root listens on 1234 until `fail` is set.
#[derive(Default)]
struct Failing {
    fail: AtomicBool,
}

impl Readers for Failing {
    fn table(&self) -> Option<Table> {
        Some(parse(""))
    }

    fn ports(&self, roots: &[u32]) -> Option<ports::Ports> {
        (!self.fail.load(Ordering::SeqCst))
            .then(|| roots.iter().map(|pid| (*pid, vec![1234])).collect())
    }
}

#[test]
fn a_failed_port_read_keeps_the_ports_and_publishes_no_change() {
    let readers = Arc::new(Failing::default());
    let env = start("failing", Some(readers.clone()));
    let events = env.client.subscribe().unwrap();
    let listed = || {
        env.client.list_terminals(None).unwrap()[0]
            .listening_ports
            .clone()
    };
    assert_eq!(listed(), Some(vec![1234]));
    readers.fail.store(true, Ordering::SeqCst);
    lock(&env.shared.ports).expire();
    assert_eq!(listed(), Some(vec![1234]));
    // Events arrive in order: every change of the two lists is before the rename.
    env.client.rename_terminal(&env.terminal, "marker").unwrap();
    let mut changes = 0;
    for event in events {
        match event.unwrap() {
            Event::TerminalPortsChanged { .. } => changes += 1,
            Event::TerminalRenamed { .. } => break,
            _ => {}
        }
    }
    assert_eq!(changes, 1);
}

/// The size of the terminal in `server.json`.
fn stored_size(env: &Env) -> (u64, u64) {
    let path = env.dir.join("state").join("server.json");
    // Between the two renames of a write there is no file for a moment.
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let t = &file["terminals"][0];
    (
        t["cols"].as_u64().unwrap_or(0),
        t["rows"].as_u64().unwrap_or(0),
    )
}

#[test]
fn a_resize_answers_while_a_write_would_block() {
    let env = start("gate", None);
    let gate = lock(&env.shared.later.gate);
    let id = env.terminal.clone();
    answers("resize", &env.client, move |c| {
        c.resize(&id, 100, 30).unwrap()
    });
    drop(gate);
}

#[test]
fn the_last_size_of_the_resizes_is_written_later() {
    let env = start("later", None);
    env.shared.later.delay_ms.store(1, Ordering::Relaxed);
    env.client.resize(&env.terminal, 90, 20).unwrap();
    env.client.resize(&env.terminal, 100, 30).unwrap();
    let end = Instant::now() + END;
    while stored_size(&env) != (100, 30) {
        assert!(Instant::now() < end, "{:?}", stored_size(&env));
        thread::yield_now();
    }
}
