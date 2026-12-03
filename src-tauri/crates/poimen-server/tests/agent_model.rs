//! The model of an agent, reported by its hooks (#1396): kept within a session, cleared by a new
//! one, set alone by a model switch, and written to the terminal list.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;

use poimen_client::Client;
use poimen_client::protocol::{AgentStatus, TerminalCreate};
use poimen_server::{Config, PtyHost, Server};
use serde_json::{Value, json};

struct Env {
    /// Ends the server and removes the directory.
    _dir: ServerDir,
    client: Client,
    terminal: String,
    seq: std::cell::Cell<u64>,
}

impl Env {
    fn new(name: &str) -> Self {
        let dir = ServerDir::new(&format!("poimen-model-{name}-"));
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
            seq: std::cell::Cell::new(0),
        }
    }

    /// Sends a report with the fields of `extra` on top of the terminal, a new `seq` and `status`.
    fn report(&self, status: &str, extra: Value) {
        self.seq.set(self.seq.get() + 1);
        let mut params = json!({
            "terminal_id": self.terminal, "seq": self.seq.get(), "status": status,
        });
        for (k, v) in extra.as_object().unwrap() {
            params[k] = v.clone();
        }
        self.client
            .request("terminal.report_agent", params)
            .unwrap();
    }

    /// A `terminal.report_model` with a new `seq`.
    fn report_model(&self, model: &str) {
        self.seq.set(self.seq.get() + 1);
        self.client
            .request(
                "terminal.report_model",
                json!({"terminal_id": self.terminal, "seq": self.seq.get(), "model": model}),
            )
            .unwrap();
    }

    fn agent(&self) -> Option<poimen_client::protocol::AgentInfo> {
        self.client.list_terminals(None).unwrap().remove(0).agent
    }

    fn model(&self) -> Option<String> {
        self.agent().and_then(|a| a.model)
    }
}

#[test]
fn a_report_sets_the_model_and_a_later_one_without_it_keeps_it() {
    let env = Env::new("keep");
    env.report(
        "idle",
        json!({"session_id": "s1", "model": "claude-opus-5-5"}),
    );
    assert_eq!(env.model().as_deref(), Some("claude-opus-5-5"));
    env.report("working", json!({"session_id": "s1"}));
    assert_eq!(env.model().as_deref(), Some("claude-opus-5-5"));
    assert_eq!(env.agent().unwrap().status, AgentStatus::Working);
    // A report without a session id is the same session.
    env.report("done", json!({}));
    assert_eq!(env.model().as_deref(), Some("claude-opus-5-5"));
}

#[test]
fn a_new_session_without_a_model_clears_it() {
    let env = Env::new("clear");
    env.report(
        "idle",
        json!({"session_id": "s1", "model": "claude-opus-5-5"}),
    );
    env.report("idle", json!({"session_id": "s2"}));
    assert_eq!(env.model(), None);
    // A new session with a model takes it.
    env.report(
        "idle",
        json!({"session_id": "s3", "model": "claude-sonnet-5-5"}),
    );
    assert_eq!(env.model().as_deref(), Some("claude-sonnet-5-5"));
}

#[test]
fn a_report_with_a_new_model_replaces_it_and_cleans_it() {
    let env = Env::new("replace");
    env.report(
        "idle",
        json!({"session_id": "s1", "model": "claude-opus-5-5"}),
    );
    env.report(
        "working",
        json!({"session_id": "s1", "model": " claude-haiku-5-5\n"}),
    );
    assert_eq!(env.model().as_deref(), Some("claude-haiku-5-5"));
}

#[test]
fn a_model_switch_changes_the_model_and_nothing_else() {
    let env = Env::new("switch");
    env.report("blocked", json!({
        "session_id": "s1", "model": "claude-opus-5-5", "agent": "claude", "message": "Allow Bash?"
    }));
    let before = env.agent().unwrap();
    env.report_model("claude-sonnet-5-5");
    let after = env.agent().unwrap();
    assert_eq!(after.model.as_deref(), Some("claude-sonnet-5-5"));
    assert_eq!(after.status, AgentStatus::Blocked);
    assert_eq!(after.message.as_deref(), Some("Allow Bash?"));
    assert_eq!(after.session_id, before.session_id);
    assert_eq!(after.agent.as_deref(), Some("claude"));
    assert_eq!(after.status_since, before.status_since);
}

#[test]
fn a_model_switch_without_an_agent_creates_none() {
    let env = Env::new("noagent");
    env.report_model("claude-opus-5-5");
    assert!(env.agent().is_none());
}

#[test]
fn the_model_is_gone_with_the_agent() {
    let env = Env::new("gone");
    env.report(
        "idle",
        json!({"session_id": "s1", "model": "claude-opus-5-5"}),
    );
    env.report("gone", json!({"session_id": "s1"}));
    assert!(env.agent().is_none());
    env.report("idle", json!({"session_id": "s1"}));
    assert_eq!(env.model(), None);
}
