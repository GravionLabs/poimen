//! `poimen mcp` in a sandbox (ADR 0044): what an agent starts there and what it is refused, with a
//! `sandbox-run` that restricts nothing. Unix-only.
#![cfg(unix)]

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use std::io::Cursor;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use poimen_client::Client;
use poimen_client::protocol::{Terminal, TerminalCreate};
use poimen_console::mcp::{self, Env};
use poimen_server::{Config, PtyHost, Server};
use serde_json::{Value, json};
use server_dir::ServerDir;

/// Reports itself idle (OSC 7501) and stays.
const CONFIG: &str = r#"{"harnesses": {
    "worker": {"command": ["sh", "-c", "printf '\\033]7501;state=idle:app=w\\007'; sleep 60"]},
    "other": {"command": ["cat"]}},
    "agents": {"worktreeStarts": "allow"}}"#;

struct Fixture {
    _guard: ServerDir,
    dir: PathBuf,
    user: Client,
    /// The client of the sandboxed lead.
    boxed: Client,
    lead: String,
    space: String,
}

fn git(dir: &Path, args: &[&str]) {
    let out = poimen_core::gui_path::command("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

fn fixture() -> Fixture {
    let guard = ServerDir::new("pmcpbox-");
    let dir = guard.canonicalize().unwrap();
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "a"]);
    git(&repo, &["branch", "w1"]);
    git(&repo, &["worktree", "add", "-q", "-b", "lead", "../lead"]);
    let home = dir.join("home");
    let file = poimen_core::settings::config_path(&home);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, CONFIG).unwrap();
    let run = dir.join("sandbox-run");
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> '{}'\nwhile [ \"$1\" != -- ]; do shift; done\nshift\nexec \"$@\"\n",
        dir.join("runs").display()
    );
    std::fs::write(&run, script).unwrap();
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o755)).unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: Some(home),
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    let server = Server::bind(config.clone()).unwrap();
    server.set_program(run.display().to_string());
    guard.serve(server);
    let user = Client::new(&config.socket);
    let root = dir.join("lead").display().to_string();
    let space = user.create_space("lead", &root).unwrap().id;
    let lead = cat(&user, &space);
    let opened = user
        .request(
            "terminal.report_sandbox",
            json!({"terminal_id": lead, "profile": "offline", "root": root, "harness": "sh"}),
        )
        .unwrap();
    let boxed = Client::new(opened["socket"].as_str().unwrap());
    Fixture {
        _guard: guard,
        dir,
        user,
        boxed,
        lead,
        space,
    }
}

fn cat(client: &Client, space: &str) -> String {
    let create = TerminalCreate {
        space_id: space.into(),
        command: Some(vec!["cat".into()]),
        ..Default::default()
    };
    client.create_terminal(&create).unwrap().id
}

impl Fixture {
    /// Calls `tool` as the lead; the answer, or the text of the refusal.
    fn call(&self, tool: &str, args: Value) -> Result<Value, String> {
        let env = Env {
            terminal_id: Some(&self.lead),
            home: Some(self.dir.join("home")),
            confirm_wait: Duration::from_secs(3),
            events_dir: None,
        };
        let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": tool, "arguments": args}});
        let mut out = Vec::new();
        mcp::serve_with(
            &self.boxed,
            &env,
            Cursor::new(format!("{request}\n")),
            &mut out,
        )
        .unwrap();
        let answer: Value = serde_json::from_slice(&out).unwrap();
        let result = &answer["result"];
        let text = result["content"][0]["text"].as_str().unwrap().to_owned();
        match result["isError"] == true {
            true => Err(text),
            false => Ok(serde_json::from_str(&text).unwrap()),
        }
    }

    fn terminal(&self, id: &Value) -> Terminal {
        let all = self.user.list_terminals(None).unwrap();
        all.into_iter().find(|t| t.id == *id).unwrap()
    }

    fn runs(&self) -> String {
        std::fs::read_to_string(self.dir.join("runs")).unwrap_or_default()
    }
}

#[test]
fn shells_and_agents_start_in_the_sandbox_of_their_starter() {
    let f = fixture();
    let shell = f.call("start_shell", json!({"command": ["cat"]})).unwrap();
    assert_eq!(
        f.terminal(&shell["terminal"]).sandbox.as_deref(),
        Some("offline")
    );
    f.call(
        "write_terminal",
        json!({"terminal": shell["terminal"], "text": "x"}),
    )
    .unwrap();
    f.call(
        "stop_terminal",
        json!({"terminal": shell["terminal"], "mode": "close"}),
    )
    .unwrap();

    let started = f
        .call(
            "start_agent",
            json!({"harness": "worker", "worktree": {"branch": "w1"}}),
        )
        .unwrap();
    assert_eq!(started["status"], "idle", "{started}");
    let path = started["worktree"]["path"].as_str().unwrap();
    let terminal = f.terminal(&started["terminal"]);
    assert_eq!(terminal.sandbox.as_deref(), Some("offline"));
    assert_eq!(terminal.cwd, path);
    assert!(
        f.runs()
            .contains(&format!("--root={path} --profile=offline")),
        "{}",
        f.runs()
    );

    let why = f
        .call("start_agent", json!({"harness": "other"}))
        .unwrap_err();
    assert!(why.contains("cat agent"), "{why}");
}

#[test]
fn what_is_outside_is_refused_without_a_question() {
    let f = fixture();
    let shell = cat(&f.user, &f.space);
    for (tool, args) in [
        ("write_terminal", json!({"terminal": shell, "text": "x"})),
        ("stop_terminal", json!({"terminal": shell, "mode": "close"})),
        ("create_space", json!({"directory": f.dir.join("repo")})),
        (
            "start_shell",
            json!({"command": ["cat"], "cwd": f.dir.join("repo")}),
        ),
    ] {
        let why = f.call(tool, args).unwrap_err();
        assert!(why.contains("not allowed from a sandbox"), "{tool}: {why}");
    }
    assert_eq!(f.runs(), "");
    f.call("read_terminal", json!({"terminal": shell})).unwrap();
}
