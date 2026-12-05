//! `terminal.resources` reads the sampled history and peaks of a terminal's memory and CPU load
//! (#1609): a terminal with a child process is sampled at once, an unknown one is not found.
#![cfg(unix)]
#![allow(clippy::disallowed_methods)] // Unix-only test: no console window to hide.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;

use std::time::{Duration, Instant};

use poimen_client::protocol::ErrorCode;
use poimen_client::{Client, ClientError, protocol::TerminalCreate};
use poimen_server::{Config, PtyHost, Server};

/// Lets other threads run for a moment (a timed receive on a channel nobody sends to).
fn pause(time: Duration) {
    let (_tx, rx) = std::sync::mpsc::channel::<()>();
    let _ = rx.recv_timeout(time);
}

#[test]
fn a_running_terminal_is_sampled_and_an_unknown_one_is_not_found() {
    let dir = ServerDir::new("poimen-resources-");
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
            command: Some(["sh", "-c", "sleep 30"].map(String::from).to_vec()),
            ..Default::default()
        })
        .unwrap()
        .id;

    // The sampler takes its first sample as soon as the terminal has its child.
    let deadline = Instant::now() + Duration::from_secs(20);
    let history = loop {
        let history = client.terminal_resources(&terminal).unwrap();
        if !history.samples.is_empty() {
            break history;
        }
        assert!(Instant::now() < deadline, "no sample of {terminal}");
        pause(Duration::from_millis(50));
    };
    assert_eq!(history.interval_ms, 10_000);
    assert_eq!(history.capacity, 60);
    let sample = &history.samples[0];
    assert!(sample.memory_bytes > 0, "{sample:?}");
    let peak = history.memory_peak.expect("a memory peak");
    assert_eq!(peak.sample, *sample);
    assert!(!peak.processes.is_empty() && peak.processes.len() <= 3);
    assert!(history.cpu_peak.is_some());

    match client.terminal_resources("t-unknown") {
        Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::NotFound),
        other => panic!("expected not_found, got {other:?}"),
    }
}
