//! The command `setupPolicy: "wait"` holds back survives a `poimen-server` restart: a real server
//! and real shells in a temp directory, never the user's. The setup waits for the file `go`, so
//! each test decides when it ends and how; the root command appends a line, so a second typing
//! shows. Unix-only, as the setup is a POSIX shell line.
#![cfg(unix)]

use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use crate::server_dir::ServerDir;
use poimen_client::Client;
use poimen_client::protocol::host::{ClientMessage, to_line};
use poimen_client::protocol::{
    AttachMode, SpaceCreate, SpaceCreateResult, TrustAnswer, decode_bytes,
};
use poimen_client::transport::Conn;
use poimen_server::Config;
use serde_json::Value;

const WAIT: Duration = Duration::from_secs(20);

struct Env {
    dir: ServerDir,
}

/// The first server with the space built: its root pane holds the command.
struct Held {
    env: Env,
    client: Client,
    down: Receiver<()>,
    root: String,
}

impl Env {
    fn start(&self, run: &str) -> (Client, Receiver<()>) {
        let state = self.dir.join("state").join("server.json");
        let config = Config {
            socket: self.dir.join(run).join("server.sock"),
            history_dir: state.with_file_name("history"),
            state_file: state,
            scrollback: 1000,
            home: Some(self.dir.join("home")),
            pty_host: crate::server_dir::pty_host(&self.dir),
        };
        let server = ServerDir::bind_after_restart(&config);
        let (tx, down) = mpsc::channel();
        server.on_shutdown(move || {
            let _ = tx.send(());
        });
        self.dir.serve(server);
        (Client::new(&config.socket), down)
    }

    fn repo(&self, file: &str) -> PathBuf {
        self.dir.join("repo").join(file)
    }

    fn state_file(&self) -> PathBuf {
        self.dir.join("state").join("server.json")
    }

    fn state(&self) -> Value {
        serde_json::from_str(&fs::read_to_string(self.state_file()).unwrap()).unwrap()
    }

    /// The `held` objects of the terminals in `server.json`.
    fn holds(&self) -> Vec<Value> {
        let state = self.state();
        let terminals = state["terminals"].as_array().cloned().unwrap_or_default();
        terminals
            .iter()
            .filter_map(|t| t.get("held").cloned())
            .collect()
    }

    fn marker(&self) -> PathBuf {
        PathBuf::from(self.holds()[0]["marker"].as_str().unwrap())
    }

    /// Lets the setup end: `ok` succeeds, anything else fails.
    fn release_setup(&self, how: &str) {
        fs::write(self.repo("go.tmp"), how).unwrap();
        fs::rename(self.repo("go.tmp"), self.repo("go")).unwrap();
    }

    fn ran(&self) -> String {
        fs::read_to_string(self.repo("dev-ran")).unwrap_or_default()
    }
}

fn held(name: &str) -> Held {
    let env = Env {
        dir: ServerDir::new(&format!("poimen-hold-{name}-")),
    };
    fs::create_dir_all(env.repo(".poimen")).unwrap();
    fs::create_dir_all(env.dir.join("home")).unwrap();
    fs::write(
        env.repo(".poimen/config.json"),
        r#"{"layout": {"panes": [{"name": "dev", "command": "echo ran >> dev-ran"}]},
            "setupPolicy": "wait",
            "setup": "while [ ! -f go ]; do sleep 0.1; done; grep -q ok go"}"#,
    )
    .unwrap();
    let (client, down) = env.start("run1");
    let cwd = env.dir.join("repo").display().to_string();
    let mut create = SpaceCreate::with_layout("work", &cwd);
    let SpaceCreateResult::TrustRequired { trust_required } =
        client.create_space_with(&create).unwrap()
    else {
        panic!("the project was trusted already");
    };
    create.trust = Some(TrustAnswer::Trust {
        hash: trust_required.hash,
    });
    let SpaceCreateResult::Created(created) = client.create_space_with(&create).unwrap() else {
        panic!("not created");
    };
    let root = created.tabs[0].active_terminal.clone();
    assert_eq!(env.holds().len(), 1, "the hold is saved with the new space");
    Held {
        env,
        client,
        down,
        root,
    }
}

impl Held {
    fn stop(&self) {
        self.client.shutdown_keeping_terminals().unwrap();
        self.down
            .recv_timeout(WAIT)
            .expect("the server did not stop");
    }
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !done() {
        assert!(Instant::now() < deadline, "timed out: {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

fn screen(client: &Client, id: &str) -> String {
    let a = client.attach(id, AttachMode::Observe, false).unwrap();
    let bytes = decode_bytes(&a.info.snapshot).unwrap();
    // The notice wraps at the width of the terminal.
    String::from_utf8_lossy(&bytes).replace(['\r', '\n'], "")
}

/// Runs one more line in the root shell: what was typed before it has run then.
fn type_end(client: &Client, env: &Env, root: &str) {
    client.input(root, "echo end >> dev-ran\r").unwrap();
    wait_for("the last line", || env.ran().contains("end"));
}

#[test]
fn a_held_command_is_typed_once_after_a_restart() {
    let held = held("restart");
    let since = held.env.holds()[0]["since_ms"].clone();
    let marker = held.env.marker();
    held.stop();
    let (client, down) = held.env.start("run2");
    assert_eq!(
        held.env.holds()[0]["since_ms"],
        since,
        "from the first start"
    );
    held.env.release_setup("ok");
    wait_for("the held command", || held.env.ran().contains("ran"));
    assert_eq!(held.env.holds(), Vec::<Value>::new());
    assert!(!marker.exists());
    // Nothing is left for a third server to type.
    client.shutdown_keeping_terminals().unwrap();
    down.recv_timeout(WAIT).unwrap();
    let (client, _) = held.env.start("run3");
    type_end(&client, &held.env, &held.root);
    assert_eq!(held.env.ran(), "ran\nend\n");
}

#[test]
fn a_setup_that_ended_while_the_server_was_down_types_the_command() {
    let held = held("down");
    let marker = held.env.marker();
    held.stop();
    held.env.release_setup("ok");
    wait_for("the marker", || {
        fs::read_to_string(&marker).is_ok_and(|t| !t.trim().is_empty())
    });
    let (client, _) = held.env.start("run2");
    wait_for("the held command", || held.env.ran().contains("ran"));
    type_end(&client, &held.env, &held.root);
    assert_eq!(held.env.ran(), "ran\nend\n");
}

#[test]
fn a_setup_that_fails_after_a_restart_leaves_the_notice() {
    let held = held("fail");
    held.stop();
    let (client, _) = held.env.start("run2");
    held.env.release_setup("no");
    wait_for("the notice", || {
        screen(&client, &held.root).contains("poimen: the setup failed; not started")
    });
    assert_eq!(held.env.holds(), Vec::<Value>::new());
    type_end(&client, &held.env, &held.root);
    assert_eq!(held.env.ran(), "end\n");
}

#[test]
fn a_wait_time_that_passed_during_the_restart_leaves_the_notice() {
    let held = held("late");
    held.stop();
    // As if the hold had started 31 minutes ago.
    let mut state = held.env.state();
    for terminal in state["terminals"].as_array_mut().unwrap() {
        if let Some(hold) = terminal.get_mut("held") {
            let since = hold["since_ms"].as_u64().unwrap();
            hold["since_ms"] = (since - 31 * 60 * 1000).into();
        }
    }
    fs::write(held.env.state_file(), state.to_string()).unwrap();
    let (client, _) = held.env.start("run2");
    wait_for("the notice", || {
        screen(&client, &held.root).contains("poimen: the setup did not finish; not started")
    });
    assert_eq!(held.env.holds(), Vec::<Value>::new());
    type_end(&client, &held.env, &held.root);
    assert_eq!(held.env.ran(), "end\n");
}

/// An empty marker is "not there yet": it stays for the hold to be dropped with.
fn empty_marker(env: &Env) -> PathBuf {
    let marker = env.marker();
    fs::write(&marker, "").unwrap();
    marker
}

#[test]
fn a_closed_terminal_drops_its_held_command_and_marker() {
    let held = held("close");
    let marker = empty_marker(&held.env);
    held.client.close_terminal(&held.root).unwrap();
    assert!(!marker.exists());
    assert_eq!(held.env.holds(), Vec::<Value>::new());
}

#[test]
fn a_terminal_whose_process_ended_drops_its_held_command_and_marker() {
    let held = held("exit");
    let marker = empty_marker(&held.env);
    held.client.input(&held.root, "exit\r").unwrap();
    wait_for("the hold to go", || {
        !marker.exists() && held.env.holds().is_empty()
    });
}

#[test]
fn a_terminal_whose_host_is_gone_at_the_restart_drops_its_held_command() {
    let held = held("gone");
    let marker = held.env.marker();
    let state = held.env.state();
    let endpoint = state["terminals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == held.root.as_str())
        .map(|t| PathBuf::from(t["endpoint"].as_str().unwrap()))
        .unwrap();
    held.stop();
    // The host ends as at a reboot: its endpoint goes.
    let conn = Conn::connect(&endpoint).unwrap();
    let kill = [
        to_line(&ClientMessage::Attach { since: 0 }),
        to_line(&ClientMessage::Kill),
    ]
    .concat();
    std::io::Write::write_all(&mut (&conn), &kill).unwrap();
    let mut lines = std::io::BufReader::new(conn.clone());
    let mut line = String::new();
    while std::io::BufRead::read_line(&mut lines, &mut line).is_ok_and(|n| n > 0)
        && !line.contains("\"exit\"")
    {
        line.clear();
    }
    drop((lines, conn));
    wait_for("the end of the host", || Conn::connect(&endpoint).is_err());
    fs::write(&marker, "ok").unwrap();
    let (client, _) = held.env.start("run2");
    assert_eq!(held.env.holds(), Vec::<Value>::new());
    assert!(!marker.exists());
    assert!(!held.env.repo("dev-ran").exists());
    // Kept as its history, which no command is held for.
    let terminals = client.list_terminals(None).unwrap();
    let root = terminals.iter().find(|t| t.id == held.root);
    assert!(root.expect("kept with its history").from_history);
}

#[test]
fn the_command_is_not_typed_until_the_removal_of_the_hold_is_saved() {
    use std::os::unix::fs::PermissionsExt;
    let held = held("unsaved");
    let dir = held.env.dir.join("state");
    let mode = |mode| fs::set_permissions(&dir, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o500);
    held.env.release_setup("ok");
    wait_for("the failed save", || {
        fs::read_to_string(dir.join("server.log")).is_ok_and(|l| l.contains("could not save"))
    });
    type_end(&held.client, &held.env, &held.root);
    let ran = held.env.ran();
    mode(0o700);
    assert_eq!(ran, "end\n");
    assert_eq!(held.env.holds().len(), 1);
    // The next try saves and types.
    wait_for("the held command", || held.env.ran() == "end\nran\n");
    assert_eq!(held.env.holds(), Vec::<Value>::new());
}
