//! The real `poimen-server hook copilot|claude|opencode` against a real server on a temp socket (#485):
//! run inside terminals of several spaces and of a space restored after a restart, with a stdin
//! that stays open, and with a server that cannot take the report (the hook log). The pause hook
//! (`hook claude-hold`, #1511) is in `hooks/hold.rs`.
//!
//! Unix-only: the terminals run `sh`. The Windows command lines of the hooks are covered by the
//! unit tests of `claude.rs` and `copilot.rs`.
#![cfg(unix)]
#![allow(clippy::disallowed_methods)] // Unix-only test: no console window to hide.

#[path = "hooks/hold.rs"]
mod hold;
#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
#[path = "hooks/spend.rs"]
mod spend;
use server_dir::ServerDir;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::protocol::{AgentInfo, AgentStatus, TerminalCreate};
use poimen_server::{Config, PtyHost, Server};

const HOOK: &str = env!("CARGO_BIN_EXE_poimen-server");

struct Env {
    dir: ServerDir,
}

impl Env {
    fn new(name: &str) -> Self {
        let dir = ServerDir::new(&format!("poimen-hooks-{name}-"));
        std::fs::create_dir_all(dir.join("work")).unwrap();
        Self { dir }
    }

    fn config(&self, run: &str) -> Config {
        Config {
            socket: self.dir.join(run).join("server.sock"),
            state_file: self.dir.join("state").join("server.json"),
            history_dir: self
                .dir
                .join("state")
                .join("server.json")
                .with_file_name("history"),
            scrollback: 1000,
            home: None,
            pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
        }
    }

    fn start(&self, run: &str) -> Client {
        let config = self.config(run);
        let server = Server::bind(config.clone()).unwrap();
        self.dir.serve(server);
        Client::new(&config.socket)
    }

    fn work(&self) -> String {
        self.dir
            .join("work")
            .canonicalize()
            .unwrap()
            .display()
            .to_string()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.dir.join("state").join("hooks.log")).unwrap_or_default()
    }

    /// Runs the hook binary directly with `payload` on stdin; `open_for` keeps stdin open that
    /// long after the payload. The state directory (and so the hook log) is the test's.
    fn hook(
        &self,
        args: &[&str],
        terminal: Option<&str>,
        socket: &Path,
        payload: &str,
        open_for: Duration,
    ) -> (std::process::ExitStatus, String, Duration) {
        let mut cmd = Command::new(HOOK);
        cmd.args(args)
            .env("POIMEN_SOCKET", socket)
            .env("POIMEN_STATE_DIR", self.dir.join("state"))
            .env_remove("POIMEN_TERMINAL_ID")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(t) = terminal {
            cmd.env("POIMEN_TERMINAL_ID", t);
        }
        let started = Instant::now();
        let mut child = cmd.spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        // The hook may exit before it has read its stdin (EPIPE); it reads only the first value.
        let _ = stdin.write_all(payload.as_bytes());
        let writer = thread::spawn(move || {
            thread::sleep(open_for);
            drop(stdin);
        });
        let out = child.wait_with_output().unwrap();
        let took = started.elapsed();
        writer.join().unwrap();
        (
            out.status,
            String::from_utf8_lossy(&out.stdout).into(),
            took,
        )
    }
}

fn sh(client: &Client, space_id: &str) -> String {
    client
        .create_terminal(&TerminalCreate {
            space_id: space_id.into(),
            command: Some(vec!["sh".into()]),
            name: Some("agent".into()),
            ..Default::default()
        })
        .unwrap()
        .id
}

fn agent(client: &Client, id: &str) -> Option<AgentInfo> {
    client
        .list_terminals(None)
        .unwrap()
        .into_iter()
        .find(|t| t.id == id)
        .and_then(|t| t.agent)
}

fn wait_for(client: &Client, id: &str, status: AgentStatus) -> AgentInfo {
    let reported = || agent(client, id).filter(|a| a.status == status);
    until(reported).unwrap_or_else(|| {
        let last = agent(client, id);
        panic!("terminal {id} never reported {status:?}: {last:?}")
    })
}

/// Asks `probe` for at most 10 s until it answers.
fn until<T>(probe: impl Fn() -> Option<T>) -> Option<T> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let found = probe();
        if found.is_some() || Instant::now() >= deadline {
            return found;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Types the Copilot CLI hook for `event` into the terminal, as Copilot CLI runs it there.
fn type_copilot_hook(client: &Client, id: &str, event: &str, session: &str) {
    let line =
        format!("printf '{{\"sessionId\":\"{session}\"}}' | '{HOOK}' hook copilot {event}\n");
    client.input(id, &line).unwrap();
}

#[test]
fn a_copilot_hook_reports_from_every_terminal_of_every_space() {
    let env = Env::new("spaces");
    let client = env.start("run");
    let mut terminals = Vec::new();
    for name in ["api", "web", "docs"] {
        let space = client.create_space(name, &env.work()).unwrap();
        // The layout's panes: agent, tests, shell.
        terminals.extend((0..3).map(|_| sh(&client, &space.id)));
    }
    for (n, id) in terminals.iter().enumerate() {
        type_copilot_hook(&client, id, "sessionStart", &format!("s{n}"));
    }
    for (n, id) in terminals.iter().enumerate() {
        let info = wait_for(&client, id, AgentStatus::Idle);
        assert_eq!(info.agent.as_deref(), Some("copilot"));
        assert_eq!(info.session_id, Some(format!("s{n}")));
        type_copilot_hook(&client, id, "agentStop", &format!("s{n}"));
    }
    for id in &terminals {
        wait_for(&client, id, AgentStatus::Done);
    }
    assert_eq!(env.log(), "", "nothing failed");
}

#[test]
fn a_terminal_adopted_after_a_restart_and_a_new_one_both_report() {
    let env = Env::new("restart");
    let first = env.start("run");
    let space = first.create_space("api", &env.work()).unwrap();
    let kept = sh(&first, &space.id);
    // A restart: the first server leaves its terminals to their hosts, the next one on the same
    // socket (which the shell's POIMEN_SOCKET names) adopts them.
    first.shutdown_keeping_terminals().unwrap();
    let config = env.config("run");
    let deadline = Instant::now() + Duration::from_secs(10);
    // The first server holds the socket's lock until its shutdown is done.
    let server = loop {
        match Server::bind(config.clone()) {
            Ok(server) => break server,
            Err(e) => assert!(
                Instant::now() < deadline,
                "the first server did not stop: {e}"
            ),
        }
        thread::sleep(Duration::from_millis(20));
    };
    env.dir.serve(server);
    let second = Client::new(&config.socket);
    let ids: Vec<String> = second
        .list_terminals(None)
        .unwrap()
        .into_iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(ids, std::slice::from_ref(&kept));
    type_copilot_hook(&second, &kept, "userPromptSubmitted", "s1");
    let info = wait_for(&second, &kept, AgentStatus::Working);
    assert_eq!(info.agent.as_deref(), Some("copilot"));
    let id = sh(&second, &space.id);
    type_copilot_hook(&second, &id, "userPromptSubmitted", "s2");
    wait_for(&second, &id, AgentStatus::Working);
    assert_eq!(env.log(), "", "nothing failed");
}

#[test]
fn a_hook_whose_stdin_stays_open_reports_without_waiting_for_its_end() {
    let env = Env::new("open-stdin");
    let client = env.start("run");
    let space = client.create_space("api", &env.work()).unwrap();
    let id = sh(&client, &space.id);
    let socket = env.config("run").socket;
    let (status, stdout, took) = env.hook(
        &["hook", "copilot", "agentStop"],
        Some(&id),
        &socket,
        r#"{"sessionId":"s1","stopReason":"end_turn"}"#,
        Duration::from_secs(4),
    );
    assert!(status.success());
    assert_eq!(stdout, "");
    assert!(
        took < Duration::from_secs(3),
        "the hook waited for EOF: {took:?}"
    );
    assert_eq!(
        agent(&client, &id).map(|a| a.status),
        Some(AgentStatus::Done)
    );
    let (status, ..) = env.hook(
        &["hook", "claude"],
        Some(&id),
        &socket,
        "{\"hook_event_name\":\"UserPromptSubmit\",\"session_id\":\"c1\"}\n",
        Duration::from_secs(4),
    );
    assert!(status.success());
    assert_eq!(
        agent(&client, &id).map(|a| (a.status, a.agent)),
        Some((AgentStatus::Working, Some("claude".into())))
    );
}

#[test]
fn a_hook_that_cannot_report_leaves_a_line_in_the_hook_log() {
    let env = Env::new("log");
    let client = env.start("run");
    let socket = env.config("run").socket;
    let payload = r#"{"sessionId":"s1"}"#;
    let quick = Duration::ZERO;

    // A terminal this server does not know (one of a server that was restarted).
    let (status, stdout, _) = env.hook(
        &["hook", "copilot", "agentStop"],
        Some("t99"),
        &socket,
        payload,
        quick,
    );
    assert!(status.success());
    assert_eq!(stdout, "", "nothing reaches the agent");
    let log = env.log();
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(log.contains("hook copilot agentStop"), "{log}");
    assert!(log.contains("terminal t99"), "{log}");
    assert!(
        log.contains("does not know the terminal (no terminal t99)"),
        "{log}"
    );

    // No server at the socket.
    let nowhere = env.dir.join("gone").join("server.sock");
    let stop = r#"{"hook_event_name":"Stop","session_id":"c1"}"#;
    env.hook(&["hook", "claude"], Some("t1"), &nowhere, stop, quick);
    let log = env.log();
    assert_eq!(log.lines().count(), 2, "{log}");
    assert!(
        log.lines().last().unwrap().contains("not reachable"),
        "{log}"
    );

    // A poimen terminal (the socket is set) without its id.
    env.hook(
        &["hook", "copilot", "agentStop"],
        None,
        &socket,
        payload,
        quick,
    );
    let log = env.log();
    assert_eq!(log.lines().count(), 3, "{log}");
    assert!(log.contains("POIMEN_TERMINAL_ID"), "{log}");

    // Not a hook of ours to report: no line (an event poimen ignores, garbage stays a line).
    let space = client.create_space("api", &env.work()).unwrap();
    let id = sh(&client, &space.id);
    env.hook(
        &["hook", "copilot", "preToolUse"],
        Some(&id),
        &socket,
        payload,
        quick,
    );
    assert_eq!(env.log().lines().count(), 3);
    env.hook(
        &["hook", "copilot", "agentStop"],
        Some(&id),
        &socket,
        "not json",
        quick,
    );
    let log = env.log();
    assert_eq!(log.lines().count(), 4, "{log}");
    assert!(log.lines().last().unwrap().contains("JSON"), "{log}");
}

/// Runs `poimen-server hook <args>` with `payload` in the terminal `id`.
fn report(env: &Env, args: &[&str], id: &str, payload: &str) {
    let socket = env.config("run").socket;
    let (status, _, _) = env.hook(args, Some(id), &socket, payload, Duration::ZERO);
    assert!(status.success());
}

#[test]
fn permission_requests_and_failed_turns_report_from_claude_code() {
    let env = Env::new("claude-new-events");
    let client = env.start("run");
    let space = client.create_space("api", &env.work()).unwrap();
    let id = sh(&client, &space.id);
    let claude = |payload: &str| report(&env, &["hook", "claude"], &id, payload);
    claude(r#"{"hook_event_name":"UserPromptSubmit","session_id":"s1"}"#);
    wait_for(&client, &id, AgentStatus::Working);
    // The request names the tool and its input.
    claude(
        r#"{"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash","tool_input":{"command":"rm -rf build"}}"#,
    );
    let info = wait_for(&client, &id, AgentStatus::Blocked);
    assert_eq!(info.message.as_deref(), Some("Bash: rm -rf build"));
    // The notification of the same question brings its text; the request after it does not
    // replace that text. One status, `blocked`, throughout.
    claude(
        r#"{"hook_event_name":"Notification","session_id":"s1","notification_type":"permission_prompt","message":"Claude needs your permission to use Bash"}"#,
    );
    // The hook returns after the server answered, so the text is there.
    assert_eq!(
        agent(&client, &id).and_then(|a| a.message).as_deref(),
        Some("Claude needs your permission to use Bash")
    );
    claude(
        r#"{"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash","tool_input":{"command":"rm -rf build"}}"#,
    );
    assert_eq!(
        agent(&client, &id).and_then(|a| a.message).as_deref(),
        Some("Claude needs your permission to use Bash")
    );
    claude(r#"{"hook_event_name":"PostToolBatch","session_id":"s1"}"#);
    let info = wait_for(&client, &id, AgentStatus::Working);
    assert_eq!(info.message, None, "a denied permission does not stay");
    claude(r#"{"hook_event_name":"StopFailure","session_id":"s1","error":"rate_limit"}"#);
    wait_for(&client, &id, AgentStatus::Error);
    claude(r#"{"hook_event_name":"PostToolUseFailure","session_id":"s1","tool_name":"Bash"}"#);
    wait_for(&client, &id, AgentStatus::Working);
    assert_eq!(env.log(), "", "nothing failed");
}

#[test]
fn permission_requests_and_errors_report_from_copilot_cli() {
    let env = Env::new("copilot-new-events");
    let client = env.start("run");
    let space = client.create_space("api", &env.work()).unwrap();
    let id = sh(&client, &space.id);
    let copilot = |event: &str, payload: &str| {
        report(&env, &["hook", "copilot", event], &id, payload);
    };
    copilot(
        "permissionRequest",
        r#"{"sessionId":"s1","toolName":"bash","toolInput":{"command":"ls"}}"#,
    );
    let info = wait_for(&client, &id, AgentStatus::Blocked);
    assert_eq!(info.message.as_deref(), Some("bash: ls"));
    copilot("postToolUseFailure", r#"{"sessionId":"s1"}"#);
    wait_for(&client, &id, AgentStatus::Working);
    copilot("errorOccurred", r#"{"sessionId":"s1"}"#);
    wait_for(&client, &id, AgentStatus::Error);
    assert_eq!(env.log(), "", "nothing failed");
}

#[test]
fn a_codex_notify_payload_in_the_arguments_reports_done_with_its_thread() {
    let env = Env::new("codex");
    let client = env.start("run");
    let space = client.create_space("api", &env.work()).unwrap();
    let id = sh(&client, &space.id);
    let socket = env.config("run").socket;
    let payload = include_str!("../fixtures/codex-notify.json");
    // Codex appends the payload as the last argument; nothing is on stdin.
    let (status, stdout, _) = env.hook(
        &["hook", "codex", "poimen-agent-hook", payload],
        Some(&id),
        &socket,
        "",
        Duration::ZERO,
    );
    assert!(status.success());
    assert_eq!(stdout, "");
    let info = wait_for(&client, &id, AgentStatus::Done);
    assert_eq!(info.agent.as_deref(), Some("codex"));
    assert_eq!(
        info.session_id.as_deref(),
        Some("b5f6c1c2-1111-4abc-9def-000000000001")
    );
    // Another event type and a payload that is not JSON report nothing and fail nothing.
    let (status, ..) = env.hook(
        &[
            "hook",
            "codex",
            "poimen-agent-hook",
            r#"{"type":"approval-requested"}"#,
        ],
        Some(&id),
        &socket,
        "",
        Duration::ZERO,
    );
    assert!(status.success());
    assert_eq!(env.log(), "");
    let (status, ..) = env.hook(
        &["hook", "codex", "poimen-agent-hook", "not json"],
        Some(&id),
        &socket,
        "",
        Duration::ZERO,
    );
    assert!(status.success());
    assert!(env.log().contains("hook codex"), "{}", env.log());
}

#[test]
fn codex_hooks_on_stdin_report_working_blocked_and_done() {
    let env = Env::new("codex-hooks");
    let client = env.start("run");
    let space = client.create_space("api", &env.work()).unwrap();
    let id = sh(&client, &space.id);
    let socket = env.config("run").socket;
    // The installed command is `'<exe>' hook codex <Event> # marker`: the shell drops the
    // comment, so the event is the last argument and the payload is on stdin.
    let send = |event: &str, payload: &str| {
        let (status, stdout, _) = env.hook(
            &["hook", "codex", event],
            Some(&id),
            &socket,
            payload,
            Duration::ZERO,
        );
        assert!(status.success());
        assert_eq!(stdout, "");
    };
    let payload = |event: &str, extra: &str| {
        format!(
            r#"{{"session_id":"thr_1","turn_id":"u1","cwd":"/w","model":"gpt-5","permission_mode":"default","transcript_path":null,"hook_event_name":"{event}"{extra}}}"#
        )
    };
    send(
        "UserPromptSubmit",
        &payload("UserPromptSubmit", r#","prompt":"hi""#),
    );
    let info = wait_for(&client, &id, AgentStatus::Working);
    assert_eq!(info.agent.as_deref(), Some("codex"));
    assert_eq!(info.session_id.as_deref(), Some("thr_1"));
    send(
        "PermissionRequest",
        &payload(
            "PermissionRequest",
            r#","tool_name":"Bash","tool_input":{"command":"cargo publish"}"#,
        ),
    );
    wait_for(&client, &id, AgentStatus::Blocked);
    send(
        "Stop",
        &payload(
            "Stop",
            r#","stop_hook_active":false,"last_assistant_message":"ok""#,
        ),
    );
    wait_for(&client, &id, AgentStatus::Done);
    assert_eq!(env.log(), "");
}

#[test]
fn the_session_events_of_opencode_report_working_blocked_and_done() {
    let env = Env::new("opencode");
    let client = env.start("run");
    let space = client.create_space("api", &env.work()).unwrap();
    let id = sh(&client, &space.id);
    let opencode = |payload: &str| report(&env, &["hook", "opencode"], &id, payload);
    // The payloads the plugin sends, as opencode 1.18.3 produced them for one turn.
    opencode(r#"{"event":"poimen.start"}"#);
    wait_for(&client, &id, AgentStatus::Idle);
    opencode(r#"{"event":"chat.message","session_id":"ses_1"}"#);
    let info = wait_for(&client, &id, AgentStatus::Working);
    assert_eq!(info.agent.as_deref(), Some("opencode"));
    assert_eq!(info.session_id.as_deref(), Some("ses_1"));
    opencode(include_str!("../fixtures/opencode-permission.json"));
    let info = wait_for(&client, &id, AgentStatus::Blocked);
    assert_eq!(info.message.as_deref(), Some("bash: rm -rf build"));
    opencode(r#"{"event":"permission.replied","session_id":"ses_1","child":false}"#);
    wait_for(&client, &id, AgentStatus::Working);
    opencode(r#"{"event":"session.status","session_id":"ses_1","child":false,"status":"idle"}"#);
    wait_for(&client, &id, AgentStatus::Done);
    assert_eq!(env.log(), "", "nothing failed");
}
