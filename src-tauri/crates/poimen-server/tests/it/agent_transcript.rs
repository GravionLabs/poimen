//! `agent.transcript` (#698): the agent transcript of a terminal, read on the server's machine,
//! against a real server on a temp socket and a temp home with fake transcripts. Never the user's
//! home or server.
#![cfg(unix)]

use crate::server_dir::ServerDir;
use std::io::Write;
use std::path::PathBuf;

use poimen_client::protocol::{
    AgentTranscript, AgentTranscriptResult, ErrorCode, Event, TerminalCreate, TranscriptState,
};
use poimen_client::{Client, ClientError};
use poimen_core::transcripts::{project_dir_name, projects_root};
use poimen_server::{Config, Server};
use serde_json::json;

const SESSION: &str = "abc-123";
const BASH: &str = r#"{"type":"assistant","uuid":"a1","timestamp":"2026-11-02T04:07:54.000Z","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"ls"}}]}}"#;
const BASH_2: &str = r#"{"type":"assistant","uuid":"a2","timestamp":"2026-11-02T04:07:58.000Z","message":{"id":"m2","role":"assistant","content":[{"type":"tool_use","id":"toolu_2","name":"Bash","input":{"command":"pwd"}}]}}"#;

struct Env {
    home: PathBuf,
    work: PathBuf,
    client: Client,
    terminal: String,
    /// Removes the directory of the server when the test ends.
    _dir: ServerDir,
}

impl Env {
    fn new(name: &str, with_home: bool) -> Self {
        let dir = ServerDir::new(&format!("poimen-transcript-{name}-"));
        std::fs::create_dir_all(dir.join("work")).unwrap();
        std::fs::create_dir_all(dir.join("home")).unwrap();
        let config = Config {
            socket: dir.join("run").join("server.sock"),
            state_file: dir.join("state").join("server.json"),
            history_dir: dir
                .join("state")
                .join("server.json")
                .with_file_name("history"),
            scrollback: 1000,
            home: with_home.then(|| dir.join("home")),
            pty_host: crate::server_dir::pty_host(&dir),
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
            home: dir.join("home"),
            work,
            client,
            terminal,
            _dir: dir,
        }
    }

    fn report(&self, seq: u64, agent: &str, session: &str) {
        self.client
            .request(
                "terminal.report_agent",
                json!({"terminal_id": self.terminal, "seq": seq, "status": "working",
                       "agent": agent, "session_id": session}),
            )
            .unwrap();
    }

    fn transcript_file(&self) -> PathBuf {
        projects_root(&self.home)
            .join(project_dir_name(&self.work.display().to_string()))
            .join(format!("{SESSION}.jsonl"))
    }

    fn append(&self, line: &str) {
        let path = self.transcript_file();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        writeln!(file, "{line}").unwrap();
    }

    fn read(&self, follower: &str, restart: bool) -> AgentTranscriptResult {
        self.client
            .agent_transcript(&self.terminal, follower, restart)
            .unwrap()
    }
}

/// The count of plain tool calls of each `main` update.
fn tools(result: &AgentTranscriptResult) -> Vec<u64> {
    result
        .updates
        .iter()
        .filter(|u| u["kind"] == "main")
        .map(|u| u["tools"].as_u64().unwrap())
        .collect()
}

#[test]
fn an_existing_transcript_gives_its_updates_once_per_follower() {
    let env = Env::new("existing", true);
    env.append(BASH);
    env.report(1, "claude", SESSION);

    let first = env.read("panel", false);
    assert_eq!(first.state, TranscriptState::Ok);
    assert_eq!(first.session.as_deref(), Some(SESSION));
    assert!(first.fresh);
    assert_eq!(tools(&first), vec![1]);

    let quiet = env.read("panel", false);
    assert!(!quiet.fresh && quiet.updates.is_empty());

    env.append(BASH_2);
    assert_eq!(tools(&env.read("panel", false)), vec![2]);

    // Another view of the same terminal starts at the beginning; the first is not disturbed.
    let other = env.read("flow", false);
    assert!(other.fresh);
    assert_eq!(tools(&other), vec![2]);
    assert!(env.read("panel", false).updates.is_empty());

    let again = env.read("panel", true);
    assert!(again.fresh);
    assert_eq!(tools(&again), vec![2]);
}

#[test]
fn a_new_session_starts_the_reader_over() {
    let env = Env::new("session", true);
    env.append(BASH);
    env.report(1, "claude", SESSION);
    assert!(env.read("panel", false).fresh);
    env.report(2, "claude", "other-1");
    // The new session has no file yet.
    assert_eq!(env.read("panel", false).state, TranscriptState::Missing);
}

#[test]
fn a_session_without_a_transcript_file_is_missing_until_it_appears() {
    let env = Env::new("missing", true);
    env.report(1, "claude", SESSION);
    let r = env.read("panel", false);
    assert_eq!(r.state, TranscriptState::Missing);
    assert!(r.updates.is_empty());
    env.append(BASH);
    let r = env.read("panel", false);
    assert_eq!((r.state, tools(&r)), (TranscriptState::Ok, vec![1]));
}

#[test]
fn a_transcript_that_cannot_be_opened_is_unreadable_with_the_reason() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new("unreadable", true);
    env.append(BASH);
    env.report(1, "claude", SESSION);
    let path = env.transcript_file();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    let r = env.read("panel", false);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    if r.state == TranscriptState::Ok {
        return; // running as root: permissions do not apply
    }
    assert_eq!(r.state, TranscriptState::Unreadable);
    assert!(r.reason.unwrap().contains(SESSION));
    assert!(r.updates.is_empty());
}

#[test]
fn a_terminal_without_a_followable_agent_has_no_agent() {
    let env = Env::new("noagent", true);
    assert_eq!(env.read("panel", false).state, TranscriptState::NoAgent);
    env.report(1, "gemini", SESSION);
    assert_eq!(env.read("panel", false).state, TranscriptState::NoAgent);
}

#[test]
fn a_codex_session_is_missing_until_its_file_is_there_and_is_then_followed() {
    let env = Env::new("codex", true);
    env.report(1, "codex", SESSION);
    assert_eq!(env.read("panel", false).state, TranscriptState::Missing);

    let dir = env.home.join(".codex/sessions/2026/12/24");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("rollout-2026-12-24T08-15-02-{SESSION}.jsonl"));
    std::fs::write(
        &file,
        include_str!("../../../poimen-core/fixtures/codex-rollout.jsonl"),
    )
    .unwrap();

    let first = env.read("panel", false);
    assert_eq!(first.state, TranscriptState::Ok);
    assert_eq!(first.session.as_deref(), Some(SESSION));
    assert!(first.fresh);
    assert_eq!(tools(&first), vec![1]);
    // What `read_agent` returns.
    assert_eq!(
        first.updates[0]["last_message"],
        "Two entries: Cargo.toml and src."
    );
    let quiet = env.read("panel", false);
    assert!(!quiet.fresh && quiet.updates.is_empty());

    let mut out = std::fs::OpenOptions::new()
        .append(true)
        .open(&file)
        .unwrap();
    writeln!(
        out,
        r#"{{"type":"response_item","payload":{{"type":"function_call","call_id":"call_2","name":"shell","arguments":"{{}}"}}}}"#
    )
    .unwrap();
    assert_eq!(tools(&env.read("panel", false)), vec![2]);
}

#[test]
fn a_server_without_a_home_finds_no_transcript() {
    let env = Env::new("nohome", false);
    env.report(1, "claude", SESSION);
    assert_eq!(env.read("panel", false).state, TranscriptState::Missing);
}

#[test]
fn an_unknown_terminal_is_not_found() {
    let env = Env::new("unknown", true);
    match env.client.agent_transcript("nope", "panel", false) {
        Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::NotFound),
        other => panic!("expected not_found, got {other:?}"),
    }
}

/// The uuids of each `main_entries` update.
fn main_entries(result: &AgentTranscriptResult) -> Vec<Vec<&str>> {
    result
        .updates
        .iter()
        .filter(|u| u["kind"] == "main_entries")
        .map(|u| {
            let entries = u["entries"].as_array().unwrap();
            entries
                .iter()
                .map(|e| e["uuid"].as_str().unwrap())
                .collect()
        })
        .collect()
}

#[test]
fn a_follower_that_asks_gets_the_messages_of_the_main_agent() {
    let env = Env::new("main-entries", true);
    env.append(BASH);
    env.report(1, "claude", SESSION);
    let read = |main_entries| {
        env.client
            .agent_transcript_with(&AgentTranscript {
                terminal_id: env.terminal.clone(),
                follower: "chat".into(),
                restart: false,
                main_entries,
            })
            .unwrap()
    };

    assert!(main_entries(&env.read("panel", false)).is_empty());
    let first = read(true);
    assert!(first.fresh);
    assert_eq!(main_entries(&first), [["a1"]]);

    env.append(BASH_2);
    let next = read(true);
    assert!(!next.fresh);
    assert_eq!(main_entries(&next), [["a2"]]);
    assert!(main_entries(&env.read("panel", false)).is_empty());

    // Switching the option restarts the reader, both ways.
    let off = read(false);
    assert!(off.fresh && main_entries(&off).is_empty());
    assert_eq!(tools(&off), vec![2]);
    let on = read(true);
    assert!(on.fresh);
    assert_eq!(main_entries(&on), [["a1", "a2"]]);
}

/// Prints an OSC 7501 report in the terminal and waits for the status event of `app`.
fn print_program_status(env: &Env, report: &str, app: &str) {
    let stream = env.client.subscribe().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for event in stream.flatten() {
            if tx.send(event).is_err() {
                return;
            }
        }
    });
    env.client
        .input(
            &env.terminal,
            &format!("printf '\\033]7501;{report}\\007'\n"),
        )
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        let event = rx.recv_timeout(left).expect("no program status");
        if matches!(&event, Event::AgentStatusChanged { agent, .. } if agent.as_deref() == Some(app))
        {
            return;
        }
    }
}

#[test]
fn the_transcript_is_found_behind_a_program_status() {
    // #1896: Claude Code reports its own status (OSC 7501, `app=claude-code`) after the hooks.
    let env = Env::new("program-status", true);
    env.append(BASH);
    env.report(1, "claude", SESSION);
    print_program_status(&env, "state=working:app=claude-code", "claude-code");
    let r = env.read("panel", false);
    assert_eq!(r.state, TranscriptState::Ok);
    assert_eq!(r.session.as_deref(), Some(SESSION));
    // A new session the hooks report behind the program status is followed.
    env.report(2, "claude", "other-1");
    assert_eq!(env.read("panel", false).state, TranscriptState::Missing);
}
