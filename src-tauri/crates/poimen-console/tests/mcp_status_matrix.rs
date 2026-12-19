//! The agent-control MCP operations against every agent status (#2136): `prompt_agent`,
//! `stop_terminal` (close without force), `wait_agent` and `read_agent` with a report, each on a
//! terminal of its own that is in the status of the row. The expected outcome of every cell is a
//! literal in [`MATRIX`]. The agent is a shell script that records each read of its terminal; its
//! hook reports go through the real Claude Code hook. Unix-only.
#![cfg(unix)]

#[path = "support/serve_answered.rs"]
mod serve_answered;
use serve_answered::serve_answered;
#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::protocol::{AgentStatus, Event, Terminal, TerminalCreate, TerminalStatus};
use poimen_console::mcp::Env;
use poimen_core::transcripts::{project_dir_name, projects_root};
use poimen_server::hook::{HookEnv, Outcome};
use poimen_server::{Config, PtyHost, Server};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Status {
    Working,
    Done,
    Blocked,
    Error,
    /// The process ended after the agent's own `done`, which stays on the pane (#1499).
    Exited,
    /// The agent's session ended; the process of the terminal still runs.
    Gone,
}

struct Row {
    status: Status,
    prompt: &'static str,
    stop: &'static str,
    wait: &'static str,
    read: &'static str,
}

/// No session is left to read a transcript of; the report counts as read all the same.
const NO_TRANSCRIPT: &str = "terminal {id} has no agent with a readable transcript (Claude Code or Copilot CLI with poimen hooks reporting a session); never typed";

/// `{id}` stands for the terminal of the cell. A prompt that is submitted names the statuses the
/// server published for it: `error` is reset to `idle` by the Enter (#1110).
const MATRIX: [Row; 6] = [
    Row {
        status: Status::Working,
        prompt: "refused: the agent is working; prompt it when it is idle; nothing typed",
        stop: "refused: terminal {id} runs an agent; closing it ends the agent. Set `force` to close it anyway; pane open",
        wait: "working, timed out; report `Fixed it.`; never typed",
        read: "message `All done.`; never typed",
    },
    Row {
        status: Status::Done,
        prompt: "submitted; working",
        stop: "refused: terminal {id} runs an agent; closing it ends the agent. Set `force` to close it anyway; pane open",
        wait: "done; report `Fixed it.`; never typed",
        read: "message `All done.`; never typed",
    },
    Row {
        status: Status::Blocked,
        prompt: "refused: the agent is blocked at a dialog; the user must answer it; nothing typed",
        stop: "refused: terminal {id} runs an agent; closing it ends the agent. Set `force` to close it anyway; pane open",
        wait: "blocked; report `Fixed it.`; never typed",
        read: "message `All done.`; never typed",
    },
    Row {
        status: Status::Error,
        prompt: "submitted; idle, working",
        stop: "refused: terminal {id} runs an agent; closing it ends the agent. Set `force` to close it anyway; pane open",
        wait: "error; report `Fixed it.`; never typed",
        read: "message `All done.`; never typed",
    },
    Row {
        status: Status::Exited,
        prompt: "InvalidParams: the terminal has ended",
        stop: "gone; pane closed",
        wait: "done; report `Fixed it.`; never typed",
        read: NO_TRANSCRIPT,
    },
    Row {
        status: Status::Gone,
        prompt: "refused: no agent reported in that terminal; nothing typed",
        stop: "ended; pane closed",
        wait: "gone; report `Fixed it.`; never typed",
        read: NO_TRANSCRIPT,
    },
];

/// The fake agent. `$1` is the prefix of its files: `.ready` once it reads raw, `.reads` with each
/// read followed by `|` (an Enter read together with the text is a paste to Claude Code, #2041).
/// The read `o` makes it report `done` by OSC 7501, the read `q` ends it.
const AGENT: &str = r#"#!/bin/sh
stty -icanon -icrnl -echo min 1 time 0
: > "$1.ready"
while :; do
  chunk=$(dd bs=4096 count=1 2>/dev/null; printf x)
  chunk=${chunk%x}
  [ -n "$chunk" ] || exit 0
  printf '%s|' "$chunk" >> "$1.reads"
  case $chunk in
    o) printf '\033]7501;state=done:app=fake\007' ;;
    q) exit 0 ;;
  esac
done
"#;

const SESSION: &str = "fake-1";

struct Fixture {
    /// Ends the server and removes the directory.
    dir: ServerDir,
    client: Client,
    socket: PathBuf,
    space: String,
    lead: String,
}

/// A worker of the lead and the prefix of its agent's files.
struct Worker {
    id: String,
    files: PathBuf,
}

impl Worker {
    fn reads(&self) -> String {
        std::fs::read_to_string(self.files.with_extension("reads")).unwrap_or_default()
    }
}

fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if check() {
            return;
        }
        thread::yield_now();
    }
    panic!("{what}");
}

/// Reports one Claude Code hook event of the terminal, as `poimen-server hook claude` does.
fn hook(socket: &std::path::Path, terminal: &str, event: &str) {
    let mut payload = json!({"hook_event_name": event, "session_id": SESSION});
    if event == "Notification" {
        payload["notification_type"] = json!("permission_prompt");
    }
    let env = HookEnv {
        terminal_id: Some(terminal.to_owned()),
        in_poimen: true,
        foreign: false,
        socket: socket.to_owned(),
        log: None,
    };
    let stdin = Cursor::new(payload.to_string().into_bytes());
    let outcome = poimen_server::claude::run_hook(stdin, &env);
    assert_eq!(outcome, Outcome::Reported, "{event}");
}

fn fixture(name: &str) -> Fixture {
    let dir = ServerDir::new(&format!("poimen-mx-{name}-"));
    std::fs::create_dir_all(dir.join("work")).unwrap();
    std::fs::write(dir.join("agent.sh"), AGENT).unwrap();
    let work = dir.join("work").canonicalize().unwrap();
    // The transcript of the fake session, in the home of the test.
    let project =
        projects_root(&dir.join("home")).join(project_dir_name(&work.display().to_string()));
    std::fs::create_dir_all(&project).unwrap();
    let line = json!({"type": "assistant", "uuid": "a1", "timestamp": "2026-11-02T04:07:54.000Z",
        "message": {"id": "m1", "role": "assistant",
            "content": [{"type": "text", "text": "All done."}]}});
    std::fs::write(
        project.join(format!("{SESSION}.jsonl")),
        format!("{line}\n"),
    )
    .unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: Some(dir.join("home")),
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    let server = Server::bind(config.clone()).unwrap();
    dir.serve(server);
    let client = Client::new(&config.socket);
    let space = client
        .create_space("work", &work.display().to_string())
        .unwrap()
        .id;
    // The lead records what is typed into it.
    let lead = client
        .create_terminal(&TerminalCreate {
            space_id: space.clone(),
            name: Some("lead".into()),
            command: Some(vec![
                "sh".into(),
                "-c".into(),
                format!("cat > {}", dir.join("typed.txt").display()),
            ]),
            ..Default::default()
        })
        .unwrap()
        .id;
    hook(&config.socket, &lead, "UserPromptSubmit");
    Fixture {
        dir,
        client,
        socket: config.socket,
        space,
        lead,
    }
}

impl Fixture {
    fn call(&self, caller: &str, name: &str, args: Value) -> Value {
        let env = Env {
            terminal_id: Some(caller),
            home: Some(self.dir.join("home")),
            confirm_wait: Duration::from_secs(5),
            events_dir: Some(self.dir.join("events")),
        };
        let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": name, "arguments": args}});
        let mut out = Vec::new();
        serve_answered(&self.client, &env, format!("{msg}\n"), &mut out);
        let line = String::from_utf8(out).unwrap();
        serde_json::from_str::<Value>(line.lines().next().unwrap()).unwrap()["result"].clone()
    }

    fn find(&self, id: &str) -> Option<Terminal> {
        self.client
            .list_terminals(None)
            .unwrap()
            .into_iter()
            .find(|t| t.id == id)
    }

    fn input(&self, id: &str, data: &str) {
        self.client.input(id, data).unwrap();
    }

    fn start(&self, name: &str) -> Worker {
        let files = self.dir.join(name);
        let id = self
            .client
            .create_terminal(&TerminalCreate {
                space_id: self.space.clone(),
                name: Some(name.into()),
                started_by: Some(self.lead.clone()),
                ..Default::default()
            })
            .unwrap()
            .id;
        // As a real start: a plain shell with the agent typed into it (`exec`, so its exit ends
        // the terminal).
        let agent = self.dir.join("agent.sh");
        self.input(
            &id,
            &format!("exec sh '{}' '{}'\r", agent.display(), files.display()),
        );
        let ready = files.with_extension("ready");
        eventually("the agent reads", || ready.exists());
        hook(&self.socket, &id, "SessionStart");
        Worker { id, files }
    }

    /// Brings the agent of the worker into `status`.
    fn enter(&self, worker: &Worker, status: Status) {
        let id = &worker.id;
        match status {
            Status::Working => hook(&self.socket, id, "UserPromptSubmit"),
            Status::Done => hook(&self.socket, id, "Stop"),
            Status::Blocked => hook(&self.socket, id, "Notification"),
            Status::Error => hook(&self.socket, id, "StopFailure"),
            Status::Gone => hook(&self.socket, id, "SessionEnd"),
            Status::Exited => {
                self.input(id, "o");
                eventually("the program status", || {
                    self.find(id)
                        .is_some_and(|t| t.agent_source.as_deref() == Some("osc7501"))
                });
                self.input(id, "q");
                eventually("the process exits", || {
                    self.find(id)
                        .is_some_and(|t| t.status == TerminalStatus::Exited)
                });
            }
        }
    }

    /// A worker in `status`.
    fn worker(&self, name: &str, status: Status) -> Worker {
        let worker = self.start(name);
        self.enter(&worker, status);
        worker
    }

    /// A worker that reported its result and then came into `status`.
    fn reported_worker(&self, name: &str, status: Status) -> Worker {
        let worker = self.start(name);
        let r = self.call(
            &worker.id,
            "report_done",
            json!({"outcome": "succeeded", "summary": "Fixed it."}),
        );
        assert_eq!(r["isError"], Value::Null, "{r}");
        self.enter(&worker, status);
        worker
    }
}

fn error_text(result: &Value) -> Option<String> {
    (result["isError"] == true).then(|| result["content"][0]["text"].as_str().unwrap().to_owned())
}

fn published(client: &Client, id: &str) -> Receiver<AgentStatus> {
    let stream = client.subscribe().unwrap();
    let id = id.to_owned();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for event in stream.flatten() {
            if let Event::AgentStatusChanged {
                terminal_id,
                status,
                ..
            } = event
                && terminal_id == id
                && tx.send(status).is_err()
            {
                return;
            }
        }
    });
    rx
}

fn name_of(status: AgentStatus) -> String {
    serde_json::to_value(status)
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned()
}

fn prompt_cell(f: &Fixture, status: Status) -> (String, String) {
    let worker = f.worker("prompted", status);
    let statuses = published(&f.client, &worker.id);
    let answered = AtomicBool::new(false);
    let result = thread::scope(|scope| {
        // The agent's `UserPromptSubmit` hook: only an Enter read on its own submits.
        scope.spawn(|| {
            while !answered.load(Ordering::SeqCst) {
                if worker.reads().ends_with("|\r|") {
                    hook(&f.socket, &worker.id, "UserPromptSubmit");
                    return;
                }
                thread::yield_now();
            }
        });
        let result = f.call(
            &f.lead,
            "prompt_agent",
            json!({"terminal": worker.id, "text": "fix it"}),
        );
        answered.store(true, Ordering::SeqCst);
        result
    });
    let cell = match error_text(&result) {
        // An ended process has nothing that could record a read.
        Some(error) if status == Status::Exited => error,
        Some(error) => {
            // A read of its own after the refusal: what was typed before would precede it.
            f.input(&worker.id, "s");
            eventually("the sentinel", || worker.reads().ends_with("s|"));
            let typed = if worker.reads() == "s|" {
                "nothing typed"
            } else {
                "typed"
            };
            format!("{error}; {typed}")
        }
        None if result["structuredContent"]["started"] == true => {
            assert!(worker.reads().starts_with("fix it"), "{}", worker.reads());
            let mut seen = Vec::new();
            while seen.last().map(String::as_str) != Some("working") {
                let status = statuses.recv_timeout(Duration::from_secs(10));
                seen.push(name_of(status.expect("the status events")));
            }
            format!("submitted; {}", seen.join(", "))
        }
        None => format!("not submitted: {}", worker.reads()),
    };
    (cell, worker.id)
}

fn stop_cell(f: &Fixture, status: Status) -> (String, String) {
    let worker = f.worker("stopped", status);
    let result = f.call(
        &f.lead,
        "stop_terminal",
        json!({"terminal": worker.id, "mode": "close"}),
    );
    let outcome = error_text(&result).unwrap_or_else(|| {
        result["structuredContent"]["outcome"]
            .as_str()
            .unwrap()
            .to_owned()
    });
    let pane = if f.find(&worker.id).is_some() {
        "pane open"
    } else {
        "pane closed"
    };
    (format!("{outcome}; {pane}"), worker.id)
}

fn wait_cell(f: &Fixture, worker: &Worker) -> String {
    let result = f.call(
        &f.lead,
        "wait_agent",
        json!({"terminal": worker.id, "timeout_s": 0}),
    );
    if let Some(error) = error_text(&result) {
        return error;
    }
    let answer = &result["structuredContent"];
    let mut cell = answer["status"].as_str().unwrap().to_owned();
    if answer["timed_out"] == true {
        cell.push_str(", timed out");
    }
    match answer["report"]["summary"].as_str() {
        Some(summary) => format!("{cell}; report `{summary}`"),
        None => format!("{cell}; no report"),
    }
}

fn read_cell(f: &Fixture, worker: &Worker) -> String {
    let result = f.call(&f.lead, "read_agent", json!({"terminal": worker.id}));
    error_text(&result).unwrap_or_else(|| {
        let message = result["structuredContent"]["message"].as_str().unwrap();
        format!("message `{message}`")
    })
}

/// Lets the lead take input and says for each of `workers` whether its report line was typed. A
/// report nobody read is the sign that the server typed what was waiting.
fn typed_into_lead(f: &Fixture, workers: &[&Worker]) -> Vec<&'static str> {
    let unread = f.reported_worker("unread", Status::Working);
    hook(&f.socket, &f.lead, "Stop");
    let typed = || std::fs::read_to_string(f.dir.join("typed.txt")).unwrap_or_default();
    let line = |id: &str| format!("poimen: terminal {id} (");
    eventually("the line of the unread report", || {
        typed().contains(&line(&unread.id))
    });
    let typed = typed();
    workers
        .iter()
        .map(|w| {
            if typed.contains(&line(&w.id)) {
                "typed"
            } else {
                "never typed"
            }
        })
        .collect()
}

fn check(status: Status) {
    let row = MATRIX.iter().find(|r| r.status == status).unwrap();
    let f = fixture(&format!("{status:?}").to_lowercase());
    let (prompt, prompted) = prompt_cell(&f, status);
    let (stop, stopped) = stop_cell(&f, status);
    let waited = f.reported_worker("waited", status);
    let wait = wait_cell(&f, &waited);
    let read_one = f.reported_worker("read", status);
    let read = read_cell(&f, &read_one);
    let typed = typed_into_lead(&f, &[&waited, &read_one]);
    let expected = |cell: &str, id: &str| cell.replace("{id}", id);
    // All four cells at once, so a failure names each one that is off.
    assert_eq!(
        [
            ("prompt_agent", prompt),
            ("stop_terminal", stop),
            ("wait_agent", format!("{wait}; {}", typed[0])),
            ("read_agent", format!("{read}; {}", typed[1])),
        ],
        [
            ("prompt_agent", expected(row.prompt, &prompted)),
            ("stop_terminal", expected(row.stop, &stopped)),
            ("wait_agent", expected(row.wait, &waited.id)),
            ("read_agent", expected(row.read, &read_one.id)),
        ],
        "{status:?}"
    );
}

#[test]
fn working() {
    check(Status::Working);
}

#[test]
fn done() {
    check(Status::Done);
}

#[test]
fn blocked() {
    check(Status::Blocked);
}

#[test]
fn error() {
    check(Status::Error);
}

#[test]
fn exited() {
    check(Status::Exited);
}

#[test]
fn gone() {
    check(Status::Gone);
}
