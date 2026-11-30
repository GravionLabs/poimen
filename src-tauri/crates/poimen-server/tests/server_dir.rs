//! The shared test guard (`src-tauri/test-support/server_dir.rs`, #1479): it ends the server and
//! the terminals of a test, then removes the directory. Unix-only: scripted `sh` children.
#![cfg(unix)]
#![allow(clippy::disallowed_methods)] // Unix-only test: no console window to hide.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::protocol::TerminalCreate;
use poimen_server::{Config, PtyHost, Server};

/// A served server with a terminal that runs for minutes; returns its client and the child's pid.
fn server_with_terminal(dir: &ServerDir) -> (Client, String) {
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 100,
        home: None,
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    dir.serve(Server::bind(config.clone()).unwrap());
    let client = Client::new(&config.socket);
    let space = client
        .create_space("work", &dir.display().to_string())
        .unwrap()
        .id;
    let pid_file = dir.join("pid");
    let script = format!(
        "echo $$ > '{0}.tmp'; mv '{0}.tmp' '{0}'; exec sleep 600",
        pid_file.display()
    );
    client
        .create_terminal(&TerminalCreate {
            space_id: space,
            command: Some(vec!["sh".into(), "-c".into(), script]),
            ..Default::default()
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !pid_file.exists() {
        assert!(Instant::now() < deadline, "the child did not start");
        std::thread::yield_now();
    }
    let pid = std::fs::read_to_string(pid_file).unwrap().trim().to_owned();
    (client, pid)
}

fn alive(pid: &str) -> bool {
    Command::new("kill")
        .args(["-0", pid])
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

fn assert_all_gone(dir: &Path, client: &Client, pid: &str) {
    assert!(client.ping().is_err(), "the server still answers");
    assert!(!alive(pid), "the child {pid} still runs");
    assert!(!dir.exists(), "{} is still there", dir.display());
}

#[test]
fn a_panicking_test_ends_its_server_and_terminals_and_leaves_no_directory() {
    let mut left: Option<(PathBuf, Client, String)> = None;
    let failed = catch_unwind(AssertUnwindSafe(|| {
        let dir = ServerDir::new("poimen-guard-panic-");
        let (client, pid) = server_with_terminal(&dir);
        left = Some((dir.to_path_buf(), client, pid));
        panic!("a failing assertion");
    }));
    assert!(failed.is_err());
    let (dir, client, pid) = left.expect("the server started");
    assert_all_gone(&dir, &client, &pid);
}

#[test]
fn terminals_a_shutdown_kept_end_with_the_directory() {
    let dir = ServerDir::new("poimen-guard-kept-");
    let (client, pid) = server_with_terminal(&dir);
    client.shutdown_keeping_terminals().unwrap();
    assert!(alive(&pid), "the shutdown keeps the terminal");
    let path = dir.to_path_buf();
    drop(dir);
    assert_all_gone(&path, &client, &pid);
}
