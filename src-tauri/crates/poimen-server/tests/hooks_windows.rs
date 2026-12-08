//! The hooks `integration install` writes on Windows (#1614, ADR 0035), run as the agents run
//! them: the installed PowerShell command, version 5.1 and 7, with the event on stdin and the
//! environment of a terminal of a real server on a temp pipe. The Unix hooks are in `hooks.rs`.

#![cfg(windows)]
#![allow(clippy::disallowed_methods)] // Test processes of a test run: no GUI app, no window to hide.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use poimen_client::Client;
use poimen_client::protocol::{AgentStatus, TerminalCreate};
use poimen_server::{Config, PtyHost, Server};
use serde_json::Value;

const SERVER: &str = env!("CARGO_BIN_EXE_poimen-server");
const SHELLS: [&str; 2] = ["powershell.exe", "pwsh.exe"];

/// `integration install <kind>` into a file of the test; the user's agent config is not touched.
fn install(dir: &ServerDir, kind: &str) -> Value {
    let file = dir.join(format!("{kind}.json"));
    let out = Command::new(SERVER)
        .args(["integration", "install", kind, "--settings"])
        .arg(&file)
        .env("USERPROFILE", dir.join("profile"))
        .env_remove("POIMEN_HOOK_EXE")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
}

/// A server with one terminal, and what a hook in that terminal has in its environment.
struct Terminal {
    dir: ServerDir,
    socket: PathBuf,
    client: Client,
    id: String,
}

impl Terminal {
    fn new(name: &str) -> Self {
        let dir = ServerDir::new(&format!("poimen-winhooks-{name}-"));
        let work: PathBuf = dir.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let socket = dir.join("run").join("server.sock");
        let state_file = dir.join("state").join("server.json");
        let server = Server::bind(Config {
            socket: socket.clone(),
            history_dir: state_file.with_file_name("history"),
            state_file,
            scrollback: 1000,
            home: None,
            pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
        })
        .unwrap();
        dir.serve(server);
        let client = Client::new(&socket);
        let space = client
            .create_space("api", &work.display().to_string())
            .unwrap();
        let id = client
            .create_terminal(&TerminalCreate {
                space_id: space.id,
                command: Some(vec!["cmd.exe".into()]),
                ..Default::default()
            })
            .unwrap()
            .id;
        Self {
            dir,
            socket,
            client,
            id,
        }
    }

    /// Runs the installed `command` in `shell` with `payload` on stdin and expects `status`: the
    /// hook returns after the server answered.
    fn hook(&self, shell: &str, command: &str, payload: &str, status: AgentStatus) {
        let mut child = Command::new(shell)
            .args(["-NoProfile", "-NonInteractive", "-Command", command])
            .env("POIMEN_SOCKET", &self.socket)
            .env("POIMEN_TERMINAL_ID", &self.id)
            .env("POIMEN_STATE_DIR", self.dir.join("state"))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .expect("the shell");
        let _ = child.stdin.take().unwrap().write_all(payload.as_bytes());
        assert!(child.wait().unwrap().success(), "{shell}: {command}");
        let agent = self
            .client
            .list_terminals(None)
            .unwrap()
            .into_iter()
            .find(|t| t.id == self.id)
            .and_then(|t| t.agent);
        let log = std::fs::read_to_string(self.dir.join("state").join("hooks.log"));
        assert_eq!(
            agent.map(|a| a.status),
            Some(status),
            "{shell}: {command}: {log:?}"
        );
    }
}

fn assert_windows_form(command: &str, args: &str) {
    assert!(command.starts_with("& '"), "{command}");
    assert!(
        command.contains(&format!("' hook {args} # poimen")),
        "{command}"
    );
    let target = poimen_server::claude::hook_target(command).unwrap();
    assert!(Path::new(&target).is_file(), "{}", target.display());
}

#[test]
fn the_installed_claude_hooks_report_working_blocked_and_done() {
    let terminal = Terminal::new("claude");
    let settings = install(&terminal.dir, "claude");
    let entry = |event: &str| {
        let hook = &settings["hooks"][event][0]["hooks"][0];
        assert_eq!(hook["shell"], "powershell", "{hook}");
        let command = hook["command"].as_str().unwrap().to_owned();
        assert_windows_form(&command, "claude");
        command
    };
    for shell in SHELLS {
        for (event, extra, status) in [
            ("UserPromptSubmit", "", AgentStatus::Working),
            (
                "Notification",
                r#","notification_type":"permission_prompt""#,
                AgentStatus::Blocked,
            ),
            ("Stop", "", AgentStatus::Done),
        ] {
            let payload = format!(r#"{{"hook_event_name":"{event}","session_id":"s1"{extra}}}"#);
            terminal.hook(shell, &entry(event), &payload, status);
        }
    }
}

#[test]
fn the_installed_copilot_hooks_report_working_blocked_and_done() {
    let terminal = Terminal::new("copilot");
    let file = install(&terminal.dir, "copilot");
    for shell in SHELLS {
        for (event, status) in [
            ("userPromptSubmitted", AgentStatus::Working),
            ("permissionRequest", AgentStatus::Blocked),
            ("agentStop", AgentStatus::Done),
        ] {
            let command = file["hooks"][event][0]["powershell"].as_str().unwrap();
            assert_windows_form(command, &format!("copilot {event}"));
            terminal.hook(shell, command, r#"{"sessionId":"s1"}"#, status);
        }
    }
}
