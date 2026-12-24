//! `terminal.list` carries the TCP ports a terminal's process tree listens on (#1375).
#![cfg(any(target_os = "linux", target_os = "macos"))]
#![allow(clippy::disallowed_methods)] // Unix-only test: no console window to hide.

use crate::server_dir::ServerDir;

use std::io::{Read, Write};

use poimen_client::Client;
use poimen_client::protocol::{AttachMode, Event, TerminalCreate, decode_bytes};
use poimen_server::{Config, Server};

/// Set in the terminal: this test binary then runs as the child that listens.
const LISTEN: &str = "POIMEN_TEST_LISTEN";

/// Set with [`LISTEN`]: the path of the real test binary the child starts as its own child.
const SPAWN: &str = "POIMEN_TEST_SPAWN";

/// The name of [`listening_child`] in this binary, for `--exact`.
const LISTENING_CHILD: &str = "ports::listening_child";

/// The child of the terminal (this binary, run with [`LISTEN`]): binds `127.0.0.1:0`, prints the
/// port and holds it until its terminal ends. A plain run of the tests does nothing here.
#[test]
fn listening_child() {
    if std::env::var_os(LISTEN).is_none() {
        return;
    }
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    if let Some(real) = std::env::var_os(SPAWN) {
        // The agent: its own port is `AGENT=`, the child it starts listens as `PORT=`.
        print!("AGENT={port};\r\n");
        std::io::stdout().flush().unwrap();
        let mut child = crate::test_env::command(real, std::env::var_os("HOME").unwrap())
            .args([LISTENING_CHILD, "--exact", "--nocapture"])
            .env(LISTEN, "1")
            .spawn()
            .unwrap();
        child.wait().unwrap();
        return;
    }
    print!("PORT={port};\r\n");
    std::io::stdout().flush().unwrap();
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
}

type Spawn = Box<dyn Fn(Vec<String>, &[(&str, &str)]) -> String>;

/// A server with a space and a function that starts a terminal running `command` with `env`.
fn start() -> (ServerDir, Client, Spawn) {
    let dir = ServerDir::new("poimen-ports-");
    std::fs::create_dir_all(dir.join("work")).unwrap();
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
    let work = dir.join("work").canonicalize().unwrap();
    let space = client
        .create_space("api", &work.display().to_string())
        .unwrap();
    let space_id = space.id.clone();
    let spawner = client.clone();
    let spawn = move |command: Vec<String>, env: &[(&str, &str)]| {
        spawner
            .create_terminal(&TerminalCreate {
                space_id: space_id.clone(),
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
    (dir, client, Box::new(spawn))
}

/// The number after `key` in what a terminal printed, read from its stream (no polling).
fn printed(client: &Client, id: &str, key: &str) -> u16 {
    let mut attachment = client.attach(id, AttachMode::Observe, false).unwrap();
    let mut out = decode_bytes(&attachment.info.snapshot).unwrap();
    loop {
        let text = String::from_utf8_lossy(&out);
        if let Some(rest) = text.split(key).nth(1)
            && let Some((port, _)) = rest.split_once(';')
        {
            return port.parse().unwrap();
        }
        match attachment.next_record().expect("the child printed no port") {
            Event::TerminalOutput { data, .. } => out.extend(decode_bytes(&data).unwrap()),
            Event::TerminalExited { .. } => panic!("the child ended: {text}"),
            _ => {}
        }
    }
}

#[test]
fn an_agents_own_port_is_not_listed_but_its_childs_is() {
    let (dir, client, spawn) = start();
    let real = std::env::current_exe().unwrap();
    // The agent CLI is found by its command name: a link to the test binary named `claude`.
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let claude = bin.join("claude");
    std::os::unix::fs::symlink(&real, &claude).unwrap();
    let real = real.display().to_string();
    let agent = spawn(
        [
            claude.display().to_string().as_str(),
            LISTENING_CHILD,
            "--exact",
            "--nocapture",
        ]
        .map(String::from)
        .to_vec(),
        &[(LISTEN, "1"), (SPAWN, real.as_str())],
    );
    let own = printed(&client, &agent, "AGENT=");
    let child = printed(&client, &agent, "PORT=");
    assert_ne!(own, child);
    let list = client.list_terminals(None).unwrap();
    let ports = list
        .iter()
        .find(|t| t.id == agent)
        .unwrap()
        .listening_ports
        .clone();
    assert_eq!(ports, Some(vec![child]));
}

#[test]
fn a_running_terminal_lists_the_port_its_child_listens_on() {
    let (dir, client, spawn) = start();
    let _keep = &dir;
    let exe = std::env::current_exe().unwrap().display().to_string();
    let listening = spawn(
        [&exe, LISTENING_CHILD, "--exact", "--nocapture"]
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
