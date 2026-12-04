//! `terminal.list` carries the TCP ports a terminal's process tree listens on (#1375).
#![cfg(any(target_os = "linux", target_os = "macos"))]
#![allow(clippy::disallowed_methods)] // Unix-only test: no console window to hide.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;

use std::io::{Read, Write};

use poimen_client::Client;
use poimen_client::protocol::{AttachMode, Event, TerminalCreate, decode_bytes};
use poimen_server::{Config, PtyHost, Server};

/// Set in the terminal: this test binary then runs as the child that listens.
const LISTEN: &str = "POIMEN_TEST_LISTEN";

/// The child of the terminal (this binary, run with [`LISTEN`]): binds `127.0.0.1:0`, prints the
/// port and holds it until its terminal ends. A plain run of the tests does nothing here.
#[test]
fn listening_child() {
    if std::env::var_os(LISTEN).is_none() {
        return;
    }
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    print!("PORT={port};\r\n");
    std::io::stdout().flush().unwrap();
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
}

#[test]
fn a_running_terminal_lists_the_port_its_child_listens_on() {
    let dir = ServerDir::new("poimen-ports-");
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
    let exe = std::env::current_exe().unwrap().display().to_string();
    let spawn = |command: Vec<String>, env: &[(&str, &str)]| {
        client
            .create_terminal(&TerminalCreate {
                space_id: space.id.clone(),
                command: Some(command),
                env: env
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
                ..Default::default()
            })
            .unwrap()
            .id
    };
    let listening = spawn(
        [&exe, "listening_child", "--exact", "--nocapture"]
            .map(String::from)
            .to_vec(),
        &[(LISTEN, "1")],
    );
    let quiet = spawn(
        ["sh", "-c", "sleep 30 & wait"].map(String::from).to_vec(),
        &[],
    );

    // The port the child printed, read from the terminal's stream: no polling, no sleep.
    let mut attachment = client
        .attach(&listening, AttachMode::Observe, false)
        .unwrap();
    let mut out = decode_bytes(&attachment.info.snapshot).unwrap();
    let port: u16 = loop {
        let text = String::from_utf8_lossy(&out);
        if let Some(rest) = text.split("PORT=").nth(1)
            && let Some((port, _)) = rest.split_once(';')
        {
            break port.parse().unwrap();
        }
        match attachment.next_record().expect("the child printed no port") {
            Event::TerminalOutput { data, .. } => out.extend(decode_bytes(&data).unwrap()),
            Event::TerminalExited { .. } => panic!("the child ended: {text}"),
            _ => {}
        }
    };

    let events = client.subscribe().unwrap();
    let list = client.list_terminals(None).unwrap();
    let find = |id: &str| list.iter().find(|t| t.id == id).unwrap().clone();
    assert_eq!(find(&listening).listening_ports, Some(vec![port]));
    assert_eq!(find(&quiet).listening_ports, Some(vec![]));

    // The first list that saw the port told the other clients.
    for event in events {
        if let Ok(Event::TerminalPortsChanged {
            terminal_id,
            listening_ports,
        }) = event
        {
            assert_eq!(terminal_id, listening);
            assert_eq!(listening_ports, vec![port]);
            break;
        }
    }
}
