//! `terminal.processes` lists the process tree of a terminal with memory and CPU load (#1608).
#![cfg(unix)]
#![allow(clippy::disallowed_methods)] // Unix-only test: no console window to hide.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;

use poimen_client::protocol::{AttachMode, ErrorCode, Event, MemoryKind, decode_bytes};
use poimen_client::{Client, ClientError, protocol::TerminalCreate};
use poimen_server::{Config, PtyHost, Server};

#[test]
fn a_terminal_lists_its_child_tree_and_an_unknown_one_is_not_found() {
    let dir = ServerDir::new("poimen-processes-");
    std::fs::create_dir_all(dir.join("work")).unwrap();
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
    let work = dir.join("work").canonicalize().unwrap();
    let space = client
        .create_space("api", &work.display().to_string())
        .unwrap();
    let terminal = client
        .create_terminal(&TerminalCreate {
            space_id: space.id.clone(),
            command: Some(
                ["sh", "-c", "sleep 30 & echo \"CHILD=$!;\"; wait"]
                    .map(String::from)
                    .to_vec(),
            ),
            ..Default::default()
        })
        .unwrap()
        .id;

    // The pid of the background child, read from the terminal's stream: no polling, no sleep.
    let mut attachment = client
        .attach(&terminal, AttachMode::Observe, false)
        .unwrap();
    let mut out = decode_bytes(&attachment.info.snapshot).unwrap();
    let child: u32 = loop {
        let text = String::from_utf8_lossy(&out);
        if let Some(rest) = text.split("CHILD=").nth(1)
            && let Some((pid, _)) = rest.split_once(';')
        {
            break pid.parse().unwrap();
        }
        match attachment.next_record().expect("the shell printed no pid") {
            Event::TerminalOutput { data, .. } => out.extend(decode_bytes(&data).unwrap()),
            Event::TerminalExited { .. } => panic!("the shell ended: {text}"),
            _ => {}
        }
    };

    let processes = client.terminal_processes(&terminal).unwrap();
    let root = &processes[0];
    assert_eq!(root.command, "sh", "{processes:?}");
    let sleep = processes
        .iter()
        .find(|p| p.pid == child)
        .unwrap_or_else(|| panic!("no child {child} in {processes:?}"));
    assert_eq!(sleep.ppid, root.pid);
    for p in &processes {
        assert!(p.memory_bytes > 0, "{p:?}");
        assert!(p.cpu_percent >= 0.0, "{p:?}");
        if cfg!(target_os = "macos") {
            assert_eq!(p.memory_kind, MemoryKind::Rss);
        }
    }

    match client.terminal_processes("t-unknown") {
        Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::NotFound),
        other => panic!("expected not_found, got {other:?}"),
    }
}
