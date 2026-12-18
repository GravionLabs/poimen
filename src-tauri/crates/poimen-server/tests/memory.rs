//! `terminal.list` carries the resident memory (#971) and the CPU load (#1607) of a terminal's
//! process tree.
#![cfg(unix)]
#![allow(clippy::disallowed_methods)] // Unix-only test: no console window to hide.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;

use poimen_client::Client;
use poimen_client::protocol::{MemoryKind, TerminalCreate};
use poimen_server::{Config, PtyHost, Server};

#[test]
fn a_running_terminal_lists_its_memory_and_an_exited_one_does_not() {
    let dir = ServerDir::new("poimen-memory-");
    std::fs::create_dir_all(dir.join("work")).unwrap();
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
    let work = dir.join("work").canonicalize().unwrap();
    let space = client
        .create_space("api", &work.display().to_string())
        .unwrap();
    let spawn = |command: &[&str]| {
        client
            .create_terminal(&TerminalCreate {
                space_id: space.id.clone(),
                command: Some(command.iter().map(|s| s.to_string()).collect()),
                ..Default::default()
            })
            .unwrap()
            .id
    };
    let events = client.subscribe().unwrap();
    let running = spawn(&["sh", "-c", "sleep 30 & wait"]);
    let exited = spawn(&["true"]);

    // Block on the server's own exit event: no polling, no sleep.
    for event in events {
        if let Ok(poimen_client::protocol::Event::TerminalExited { terminal_id, .. }) = event
            && terminal_id == exited
        {
            break;
        }
    }
    let list = client.list_terminals(None).unwrap();
    let find = |id: &str| list.iter().find(|t| t.id == id).unwrap().clone();
    let (r, e) = (find(&running), find(&exited));
    assert!(r.memory_bytes.is_some_and(|b| b > 0), "{r:?}");
    assert_eq!(e.memory_bytes, None);
    let kind = if cfg!(target_os = "linux") {
        MemoryKind::Pss
    } else {
        MemoryKind::Rss
    };
    assert_eq!(r.memory_kind, Some(kind));
    assert_eq!(e.memory_kind, None);
    // A value needs two table reads; whether the history sampler took one before this list is
    // timing. The unit tests cover the values.
    let cores = std::thread::available_parallelism().unwrap().get();
    assert!(
        r.cpu_percent.is_none_or(|c| c as usize <= cores * 100),
        "{r:?}"
    );
    assert_eq!(e.cpu_percent, None);
}
