//! `terminal.mark_seen`: the acknowledgement of a done agent (#1369).

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::protocol::{AgentInfo, TerminalCreate};
use poimen_server::{Config, PtyHost, Server};
use serde_json::json;

struct Env {
    _dir: ServerDir,
    client: Client,
    terminal: String,
}

impl Env {
    fn new() -> Self {
        let dir = ServerDir::new("poimen-seen-");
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
        let deadline = Instant::now() + Duration::from_secs(10);
        let server = loop {
            match Server::bind(config.clone()) {
                Ok(s) => break s,
                Err(e) => assert!(Instant::now() < deadline, "bind: {e}"),
            }
            thread::sleep(Duration::from_millis(20));
        };
        dir.serve(server);
        let client = Client::new(&config.socket);
        let work = dir.join("work").canonicalize().unwrap();
        let space = client
            .create_space("api", &work.display().to_string())
            .unwrap();
        let terminal = client
            .create_terminal(&TerminalCreate {
                space_id: space.id,
                command: Some(vec!["sh".into()]),
                ..Default::default()
            })
            .unwrap()
            .id;
        Self {
            _dir: dir,
            client,
            terminal,
        }
    }

    fn report(&self, seq: u64, status: &str) {
        let r = self
            .client
            .request(
                "terminal.report_agent",
                json!({"terminal_id": self.terminal, "seq": seq, "status": status}),
            )
            .unwrap();
        assert!(r["accepted"].as_bool().unwrap());
    }

    fn agent(&self) -> Option<AgentInfo> {
        self.client
            .list_terminals(None)
            .unwrap()
            .into_iter()
            .find(|t| t.id == self.terminal)
            .and_then(|t| t.agent)
    }
}

fn seen(agent: &AgentInfo) -> bool {
    agent
        .seen_at
        .is_some_and(|at| at > agent.status_since.unwrap_or(0))
}

#[test]
fn a_done_agent_is_unseen_until_marked_and_unseen_again_after_the_next_turn() {
    let env = Env::new();
    env.report(1, "done");
    assert!(!seen(&env.agent().unwrap()));

    env.client.mark_seen(&env.terminal).unwrap();
    assert!(seen(&env.agent().unwrap()));

    // The same status reported again keeps the acknowledgement.
    env.report(2, "done");
    assert!(seen(&env.agent().unwrap()));

    // A new turn and its end is a new, unseen `done`.
    env.report(3, "working");
    env.report(4, "done");
    assert!(!seen(&env.agent().unwrap()));
}

#[test]
fn marking_a_terminal_without_an_agent_changes_nothing_and_an_unknown_one_fails() {
    let env = Env::new();
    env.client.mark_seen(&env.terminal).unwrap();
    assert!(env.agent().is_none());
    assert!(env.client.mark_seen("nope").is_err());
}
