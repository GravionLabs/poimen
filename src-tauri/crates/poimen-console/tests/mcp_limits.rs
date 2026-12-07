//! `limit_state` and `poimen limits` (ADR 0033, #1513) against an in-process poimen-server with a
//! stubbed limit source (no network), and a fake server without `limits.get`. Unix-only.
#![cfg(unix)]

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::io::{BufRead, BufReader, Cursor, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::process::Output;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::protocol::{AgentStatus, TerminalCreate};
use poimen_console::mcp::{self, Env};
use poimen_core::gui_path;
use poimen_core::usage::{Login, Window};
use poimen_server::limits::LimitSource;
use poimen_server::{Config, PtyHost, Server};
use serde_json::{Value, json};

const LATER: &str = "2099-06-15T12:00:00Z";

/// Answers the windows the test set.
struct Usage(Mutex<Result<Vec<Window>, String>>);

impl LimitSource for Usage {
    fn read(&self, _agent: &str, _login: &Login, _home: &Path) -> Result<Vec<Window>, String> {
        self.0.lock().unwrap().clone()
    }
}

struct Fixture {
    _guard: ServerDir,
    config: Config,
    client: Client,
    lead: String,
    usage: Arc<Usage>,
    sweep: Box<dyn Fn(Instant)>,
}

/// A server with a Claude account `work` in the config and one terminal for the Claude agent that
/// makes the server read the default login.
fn fixture(name: &str) -> Fixture {
    let guard = ServerDir::new(&format!("poimen-mcpls-{name}-"));
    let dir = guard.canonicalize().unwrap();
    let home = dir.join("home");
    let file = poimen_core::settings::config_path(&home);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let settings = json!({"accounts": {"claude": [{"name": "work", "dir": "~/.claude-work"}]}});
    std::fs::write(file, settings.to_string()).unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: Some(home),
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    let server = Server::bind(config.clone()).unwrap();
    let usage = Arc::new(Usage(Mutex::new(Err("not set".into()))));
    server.set_limit_source(usage.clone());
    let sweep = Box::new(server.limits_sweeper());
    guard.serve(server);
    let client = Client::new(&config.socket);
    let space = client
        .create_space("own", &dir.display().to_string())
        .unwrap()
        .id;
    let lead = client
        .create_terminal(&TerminalCreate {
            space_id: space,
            command: Some(vec!["sh".into(), "-c".into(), "sleep 60".into()]),
            ..Default::default()
        })
        .unwrap()
        .id;
    Fixture {
        _guard: guard,
        config,
        client,
        lead,
        usage,
        sweep,
    }
}

impl Fixture {
    /// The server reads this answer for the default login.
    fn read(&self, answer: Result<Vec<Window>, String>) {
        self.client
            .request(
                "terminal.report_agent",
                json!({"terminal_id": self.lead, "seq": 1, "status": AgentStatus::Working,
                    "agent": "claude"}),
            )
            .unwrap();
        *self.usage.0.lock().unwrap() = answer;
        (self.sweep)(Instant::now() + Duration::from_secs(3600));
    }

    fn tool(&self, arguments: Value) -> Value {
        call(&self.client, self.config.home.clone(), arguments)
    }

    fn cli(&self, args: &[&str]) -> Output {
        let home = self.config.home.as_ref().unwrap();
        gui_path::command(env!("CARGO_BIN_EXE_poimen"))
            .args(args)
            .env("HOME", home)
            .env_remove("XDG_CONFIG_HOME")
            .env("POIMEN_SOCKET", &self.config.socket)
            .output()
            .unwrap()
    }
}

/// The result of `tools/call limit_state`.
fn call(client: &Client, home: Option<std::path::PathBuf>, arguments: Value) -> Value {
    let env = Env {
        terminal_id: None,
        home,
        confirm_wait: Duration::from_secs(3),
        events_dir: None,
    };
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "limit_state", "arguments": arguments}});
    let mut out = Vec::new();
    mcp::serve_with(client, &env, Cursor::new(format!("{msg}\n")), &mut out).unwrap();
    let line = String::from_utf8(out).unwrap();
    serde_json::from_str::<Value>(line.lines().next().unwrap()).unwrap()["result"].clone()
}

fn five_hour(percent: f64) -> Result<Vec<Window>, String> {
    Ok(vec![Window {
        label: "5h".into(),
        used_percent: Some(percent),
        resets_at: Some(LATER.into()),
    }])
}

#[test]
fn the_tool_and_the_command_answer_the_same_accounts() {
    let f = fixture("same");
    f.read(five_hour(86.0));
    let r = f.tool(json!({}));
    assert_eq!(r["isError"], Value::Null, "{r}");
    let state = &r["structuredContent"];
    let accounts = state["accounts"].as_array().unwrap();
    assert_eq!(accounts.len(), 2, "{state}");
    let default = &accounts[0];
    assert_eq!(default["agent"], "claude");
    assert_eq!(default["account"], "default");
    assert_eq!(default["gated"], true);
    assert_eq!(
        default["gate"],
        json!({"window": "five_hour", "resetsAt": LATER})
    );
    assert_eq!(default["windows"][0]["utilization"], 0.86);
    assert!(default["windows"][0]["readAt"].as_u64().unwrap() > 0);
    // Configured, never read.
    assert_eq!(
        accounts[1],
        json!({"agent": "claude", "account": "work", "windows": [], "gated": "unknown",
            "error": "no limit reading"})
    );

    let out = f.cli(&["limits", "--json"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        &serde_json::from_slice::<Value>(&out.stdout).unwrap(),
        state
    );

    let out = f.cli(&["limits"]);
    assert!(out.status.success(), "{out:?}");
    let table = String::from_utf8(out.stdout).unwrap();
    let rows: Vec<Vec<&str>> = table
        .lines()
        .map(|l| l.split_whitespace().collect())
        .collect();
    assert_eq!(rows[0], ["AGENT", "ACCOUNT", "GATED", "WINDOWS"]);
    assert_eq!(
        rows[1].join(" "),
        format!("claude default yes 5h 86 % (5h resets {LATER})")
    );
    assert_eq!(rows[2].join(" "), "claude work unknown (no limit reading)");
}

#[test]
fn one_account_is_asked_by_name_and_a_failed_reading_is_unknown_with_its_error() {
    let f = fixture("one");
    f.read(five_hour(3.0));
    let r = f.tool(json!({"account": "default"}));
    let accounts = r["structuredContent"]["accounts"].as_array().unwrap();
    assert_eq!(accounts.len(), 1, "{r}");
    assert_eq!(accounts[0]["gated"], false);

    f.read(Err("no Claude Code login found".into()));
    let r = f.tool(json!({"account": "default"}));
    let default = &r["structuredContent"]["accounts"][0];
    assert_eq!(default["gated"], "unknown", "{r}");
    assert_eq!(
        default["error"],
        "the last limit reading failed: no Claude Code login found"
    );

    for bad in [
        json!({"account": "nobody"}),
        json!({"account": 1}),
        json!({"x": 1}),
    ] {
        let r = f.tool(bad.clone());
        assert_eq!(r["isError"], true, "{bad}: {r}");
    }
}

#[test]
fn a_server_without_limits_get_is_an_error_that_names_its_version() {
    let dir = ServerDir::new("poimen-mcpls-old-");
    let socket = dir.join("s.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    std::fs::set_permissions(&*dir, PermissionsExt::from_mode(0o700)).unwrap();
    std::thread::spawn(move || {
        while let Ok((conn, _)) = listener.accept() {
            std::thread::spawn(move || {
                let mut out = conn.try_clone().unwrap();
                for line in BufReader::new(conn).lines() {
                    let Ok(line) = line else { return };
                    let req: Value = serde_json::from_str(&line).unwrap();
                    let answer = match req["method"].as_str() {
                        Some("ping") => json!({"id": req["id"], "result": {"version": "0.1.2",
                            "protocol": poimen_client::protocol::PROTOCOL_VERSION, "pid": 1}}),
                        _ => json!({"id": req["id"], "error": {"code": "unknown_method",
                            "message": "unknown method"}}),
                    };
                    if writeln!(out, "{answer}").is_err() {
                        return;
                    }
                }
            });
        }
    });
    let why = "poimen-server 0.1.2 has no `limits.get`";

    let r = call(&Client::new(&socket), None, json!({}));
    assert_eq!(r["isError"], true, "{r}");
    assert!(
        r["content"][0]["text"].as_str().unwrap().contains(why),
        "{r}"
    );

    let out = gui_path::command(env!("CARGO_BIN_EXE_poimen"))
        .args(["limits", "--json"])
        .env("POIMEN_SOCKET", &socket)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(why),
        "{out:?}"
    );
}
