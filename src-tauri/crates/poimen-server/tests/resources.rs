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

/// The state directory of the samples tests: the file lies next to `server.json`.
fn config(dir: &ServerDir, socket: &str) -> Config {
    Config {
        socket: dir.join("run").join(socket),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: None,
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    }
}

/// The complete JSON lines of `file`; a partial last line is skipped like a reader does.
fn lines(file: &std::path::Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Waits for the first line of `terminal` in `file`.
fn line_of(file: &std::path::Path, terminal: &str) -> serde_json::Value {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(l) = lines(file)
            .into_iter()
            .find(|l| l["terminal_id"] == terminal)
        {
            return l;
        }
        assert!(Instant::now() < deadline, "no line for {terminal}");
        pause(Duration::from_millis(50));
    }
}

fn sleeper(client: &Client, space: &str) -> String {
    client
        .create_terminal(&TerminalCreate {
            space_id: space.to_string(),
            command: Some(["sh", "-c", "sleep 30"].map(String::from).to_vec()),
            ..Default::default()
        })
        .unwrap()
        .id
}

#[test]
fn samples_are_written_to_a_file_that_a_restart_appends_to() {
    let dir = ServerDir::new("poimen-samples-");
    std::fs::create_dir_all(dir.join("work")).unwrap();
    let file = dir.join("state").join("resources.jsonl");
    let work = dir.join("work").canonicalize().unwrap();

    let first = config(&dir, "one.sock");
    let server = Server::bind(first.clone()).unwrap();
    dir.serve(server);
    let client = Client::new(&first.socket);
    let space = client
        .create_space("api", &work.display().to_string())
        .unwrap();
    let one = sleeper(&client, &space.id);
    let line = line_of(&file, &one);
    assert_eq!(line["v"], 1);
    assert_eq!(line["space_id"], space.id.as_str());
    assert_eq!(line["cwd"], work.display().to_string());
    assert!(matches!(line["memory_kind"].as_str(), Some("pss" | "rss")));
    assert!(line["memory_bytes"].as_u64().unwrap() > 0);
    assert!(line["at_ms"].as_u64().unwrap() > 0);
    assert!(line["cpu_percent"].is_number());
    assert!(!line["processes"].as_array().unwrap().is_empty());
    assert!(line.get("agent").is_none());
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let before = lines(&file).len();
    client.shutdown().unwrap();

    // The next server appends to the file: the old lines are still there.
    let second = config(&dir, "two.sock");
    dir.serve(ServerDir::bind_after_restart(&second));
    let client = Client::new(&second.socket);
    let space = client
        .create_space("web", &work.display().to_string())
        .unwrap();
    let two = sleeper(&client, &space.id);
    line_of(&file, &two);
    let all = lines(&file);
    assert!(all.len() > before);
    assert!(
        all[..before]
            .iter()
            .any(|l| l["terminal_id"] == one.as_str())
    );
}
