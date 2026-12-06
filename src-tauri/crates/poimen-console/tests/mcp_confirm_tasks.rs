//! Confirmations and grant requests as MCP tasks (#1601, ADR 0021): the stdio JSON-RPC of
//! `poimen mcp` against an in-process poimen-server, with a stand-in for the app. Every request is
//! a fresh `serve_with`, as a new `poimen mcp` process would be. Unix-only.
#![cfg(unix)]

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::io::Cursor;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::protocol::{
    AgentGrantAnswer, ClientInfo, ClientKind, Event, EventsSubscribe, TerminalCreate,
    TerminalStatus,
};
use poimen_console::mcp::{self, Env};
use poimen_server::{Config, PtyHost, Server};
use serde_json::{Value, json};

struct Fixture {
    _dir: ServerDir,
    client: Client,
    own: String,
    other: String,
    lead: String,
}

fn fixture(name: &str) -> Fixture {
    let dir = ServerDir::new(&format!("poimen-mcpct-{name}-"));
    std::fs::create_dir_all(dir.join("work")).unwrap();
    std::fs::create_dir_all(dir.join("other")).unwrap();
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
    let make_space = |name: &str| {
        let path = dir.join(name).canonicalize().unwrap();
        client
            .create_space(name, &path.display().to_string())
            .unwrap()
            .id
    };
    let (own, other) = (make_space("work"), make_space("other"));
    let lead = client
        .create_terminal(&TerminalCreate {
            space_id: own.clone(),
            name: Some("lead".into()),
            command: Some(vec!["sh".into(), "-c".into(), "sleep 60".into()]),
            ..Default::default()
        })
        .unwrap()
        .id;
    Fixture {
        _dir: dir,
        client,
        own,
        other,
        lead,
    }
}

fn app(client: &Client) -> Receiver<Event> {
    let stream = client
        .subscribe_with(EventsSubscribe {
            client: Some(ClientInfo {
                kind: ClientKind::App,
                pid: std::process::id(),
            }),
            confirms: true,
            ..Default::default()
        })
        .unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for event in stream.flatten() {
            if tx.send(event).is_err() {
                return;
            }
        }
    });
    rx
}

const META: &str = "io.modelcontextprotocol/protocolVersion";
const CAPS: &str = "io.modelcontextprotocol/clientCapabilities";
const WAIT: Duration = Duration::from_secs(30);

/// One JSON-RPC request of `terminal`, in a process of its own.
fn rpc(
    f: &Fixture,
    terminal: &str,
    method: &str,
    params: Value,
    tasks: bool,
    wait: Duration,
) -> Value {
    let env = Env {
        terminal_id: Some(terminal),
        home: None,
        confirm_wait: wait,
        events_dir: None,
    };
    let mut params = params;
    params["_meta"] = json!({META: "2026-07-28"});
    if tasks {
        params["_meta"][CAPS] = json!({"extensions": {"io.modelcontextprotocol/tasks": {}}});
    }
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let mut out = Vec::new();
    mcp::serve_with(&f.client, &env, Cursor::new(format!("{msg}\n")), &mut out).unwrap();
    let line = String::from_utf8(out).unwrap();
    serde_json::from_str(line.lines().next().unwrap()).unwrap()
}

fn shell_in_other(f: &Fixture, wait: Duration) -> Value {
    rpc(
        f,
        &f.lead,
        "tools/call",
        json!({"name": "start_shell", "arguments": {
            "command": ["sh", "-c", "sleep 60"], "space": f.other, "name": "job"}}),
        true,
        wait,
    )
}

fn get(f: &Fixture, task: &str) -> Value {
    rpc(f, &f.lead, "tasks/get", json!({"taskId": task}), true, WAIT)
}

fn task_id(r: &Value) -> String {
    assert_eq!(r["result"]["resultType"], "task", "{r}");
    assert_eq!(r["result"]["status"], "working", "{r}");
    r["result"]["taskId"].as_str().unwrap().to_owned()
}

/// The next event `pick` accepts.
fn next<T>(rx: &Receiver<Event>, pick: impl Fn(&Event) -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let e = rx.recv_timeout(left).expect("the awaited event");
        if let Some(v) = pick(&e) {
            return v;
        }
    }
}

fn asked(rx: &Receiver<Event>) -> String {
    next(rx, |e| match e {
        Event::AgentConfirmRequested { id, .. } => Some(id.clone()),
        _ => None,
    })
}

fn resolved(rx: &Receiver<Event>, id: &str) {
    next(rx, |e| match e {
        Event::AgentConfirmResolved { id: r } if r == id => Some(()),
        _ => None,
    });
}

fn shells_in_other(f: &Fixture) -> usize {
    f.client
        .list_terminals(Some(&f.other))
        .unwrap()
        .iter()
        .filter(|t| t.name == "job")
        .count()
}

#[test]
fn a_cross_space_write_is_a_task_and_its_yes_is_applied_once() {
    let f = fixture("yes");
    let rx = app(&f.client);
    let task = task_id(&shell_in_other(&f, WAIT));
    let id = asked(&rx);
    assert!(
        task.ends_with(&id),
        "the task id is derived from {id}: {task}"
    );
    // Nothing is made while the user has not answered.
    let r = get(&f, &task);
    assert_eq!(r["result"]["status"], "working", "{r}");
    assert_eq!(shells_in_other(&f), 0);

    f.client.answer_agent_confirm(&id, true).unwrap();
    resolved(&rx, &id);
    let r = get(&f, &task);
    assert_eq!(r["result"]["status"], "completed", "{r}");
    let tool = &r["result"]["result"];
    assert_eq!(tool["isError"], Value::Null, "{r}");
    assert_eq!(tool["structuredContent"]["space"], f.other);
    assert_eq!(shells_in_other(&f), 1);

    // The answer is used: a second poll, from any process, never makes a second shell.
    let r = get(&f, &task);
    assert_eq!(r["result"]["status"], "completed", "{r}");
    assert_eq!(r["result"]["result"]["isError"], true);
    assert!(
        r["result"]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("never applied twice"),
        "{r}"
    );
    assert_eq!(shells_in_other(&f), 1);
}

#[test]
fn a_denial_completes_with_the_refusal_of_today() {
    let f = fixture("no");
    let rx = app(&f.client);
    let task = task_id(&shell_in_other(&f, WAIT));
    f.client.answer_agent_confirm(&asked(&rx), false).unwrap();
    let r = get(&f, &task);
    assert_eq!(r["result"]["status"], "completed", "{r}");
    assert_eq!(r["result"]["result"]["isError"], true);
    assert_eq!(
        r["result"]["result"]["content"][0]["text"],
        "refused: the user declined the write into another space"
    );
    assert_eq!(shells_in_other(&f), 0);
}

#[test]
fn an_unanswered_question_times_out_as_completed() {
    let f = fixture("timeout");
    let rx = app(&f.client);
    // A wait of nothing: the first poll is past it.
    let task = task_id(&shell_in_other(&f, Duration::ZERO));
    let id = asked(&rx);
    let r = get(&f, &task);
    assert_eq!(r["result"]["status"], "completed", "{r}");
    assert!(
        r["result"]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("did not answer in time"),
        "{r}"
    );
    // The app's dialog is settled, and a late answer is refused.
    resolved(&rx, &id);
    assert!(f.client.answer_agent_confirm(&id, true).is_err());
    assert_eq!(shells_in_other(&f), 0);
}

#[test]
fn cancel_withdraws_the_question_and_ends_no_terminal() {
    let f = fixture("cancel");
    let rx = app(&f.client);
    let task = task_id(&shell_in_other(&f, WAIT));
    let id = asked(&rx);
    let r = rpc(
        &f,
        &f.lead,
        "tasks/cancel",
        json!({"taskId": task}),
        true,
        WAIT,
    );
    assert_eq!(r["result"]["status"], "cancelled", "{r}");
    resolved(&rx, &id);
    // Withdrawn: the app's answer comes too late, nothing is made.
    assert!(f.client.answer_agent_confirm(&id, true).is_err());
    let r = get(&f, &task);
    assert_eq!(r["result"]["status"], "cancelled", "{r}");
    assert_eq!(shells_in_other(&f), 0);
    let lead = f.client.list_terminals(None).unwrap();
    let lead = lead.iter().find(|t| t.id == f.lead).unwrap();
    assert_ne!(lead.status, TerminalStatus::Exited);
}

#[test]
fn only_the_asking_terminal_polls_its_task() {
    let f = fixture("caller");
    let rx = app(&f.client);
    let task = task_id(&shell_in_other(&f, WAIT));
    f.client.answer_agent_confirm(&asked(&rx), true).unwrap();
    let other = f
        .client
        .create_terminal(&TerminalCreate {
            space_id: f.own.clone(),
            name: Some("other".into()),
            command: Some(vec!["sh".into(), "-c".into(), "sleep 60".into()]),
            ..Default::default()
        })
        .unwrap()
        .id;
    let r = rpc(&f, &other, "tasks/get", json!({"taskId": task}), true, WAIT);
    assert_eq!(r["error"]["code"], -32602, "{r}");
    assert_eq!(shells_in_other(&f), 0);
    // The asker still gets the answer.
    assert_eq!(get(&f, &task)["result"]["status"], "completed");
    assert_eq!(shells_in_other(&f), 1);
}

#[test]
fn without_the_extension_or_a_question_nothing_is_a_task() {
    let f = fixture("plain");
    // No app: the write is refused at once, as today, also with the extension.
    let r = shell_in_other(&f, WAIT);
    assert_eq!(r["result"]["resultType"], "complete", "{r}");
    assert_eq!(r["result"]["isError"], true);
    assert!(
        r["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("poimen is not open")
    );
    // A write in the own space asks nothing: a plain result.
    let r = rpc(
        &f,
        &f.lead,
        "tools/call",
        json!({"name": "start_shell", "arguments": {"command": ["sh", "-c", "sleep 60"]}}),
        true,
        WAIT,
    );
    assert_eq!(r["result"]["resultType"], "complete", "{r}");
    assert_eq!(r["result"]["structuredContent"]["space"], f.own);
    // Without the extension a question holds the call until the answer, as today.
    let rx = app(&f.client);
    let client = f.client.clone();
    let answer = thread::spawn(move || client.answer_agent_confirm(&asked(&rx), false));
    let r = rpc(
        &f,
        &f.lead,
        "tools/call",
        json!({"name": "start_shell", "arguments": {
            "command": ["sh", "-c", "sleep 60"], "space": f.other, "name": "job"}}),
        false,
        WAIT,
    );
    answer.join().unwrap().unwrap();
    assert_eq!(r["result"]["isError"], true, "{r}");
    assert!(r["result"].get("taskId").is_none());
}

#[test]
fn request_grant_is_a_task_and_makes_one_grant() {
    let f = fixture("grant");
    let rx = app(&f.client);
    let r = rpc(
        &f,
        &f.lead,
        "tools/call",
        json!({"name": "request_grant", "arguments": {
            "plan": "build both", "spaces": [f.other], "tools": ["start_shell"], "max_agents": 2}}),
        true,
        WAIT,
    );
    let task = task_id(&r);
    let id = next(&rx, |e| match e {
        Event::AgentGrantRequested { id, .. } => Some(id.clone()),
        _ => None,
    });
    assert!(task.ends_with(&id), "{task}");
    assert_eq!(get(&f, &task)["result"]["status"], "working");
    assert!(f.client.agent_grants().unwrap().grants.is_empty());

    f.client
        .answer_agent_grant(&AgentGrantAnswer {
            id: id.clone(),
            approve: true,
            spaces: None,
            max_agents: Some(1),
            worktrees: None,
        })
        .unwrap();
    let r = get(&f, &task);
    assert_eq!(r["result"]["status"], "completed", "{r}");
    let answer = &r["result"]["result"]["structuredContent"];
    assert_eq!(answer["granted"], true, "{r}");
    assert_eq!(answer["grant"]["max_agents"], 1);
    let grants = f.client.agent_grants().unwrap().grants;
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].id, id);

    // Used: a second poll does not grant again.
    let r = get(&f, &task);
    assert_eq!(r["result"]["result"]["isError"], true, "{r}");
    assert_eq!(f.client.agent_grants().unwrap().grants.len(), 1);
    // Inside the grant the write needs no question: a plain result.
    let r = shell_in_other(&f, WAIT);
    assert_eq!(r["result"]["resultType"], "complete", "{r}");
    assert_eq!(r["result"]["structuredContent"]["space"], f.other);
}

#[test]
fn a_cancelled_grant_request_grants_nothing() {
    let f = fixture("grant-cancel");
    let rx = app(&f.client);
    let r = rpc(
        &f,
        &f.lead,
        "tools/call",
        json!({"name": "request_grant", "arguments": {
            "plan": "build", "spaces": [f.other], "tools": ["start_shell"], "max_agents": 1}}),
        true,
        WAIT,
    );
    let task = task_id(&r);
    let id = next(&rx, |e| match e {
        Event::AgentGrantRequested { id, .. } => Some(id.clone()),
        _ => None,
    });
    let r = rpc(
        &f,
        &f.lead,
        "tasks/cancel",
        json!({"taskId": task}),
        true,
        WAIT,
    );
    assert_eq!(r["result"]["status"], "cancelled", "{r}");
    next(&rx, |e| match e {
        Event::AgentGrantResolved { id: r } if *r == id => Some(()),
        _ => None,
    });
    let late = AgentGrantAnswer {
        id,
        approve: true,
        spaces: None,
        max_agents: None,
        worktrees: None,
    };
    assert!(f.client.answer_agent_grant(&late).is_err());
    assert_eq!(get(&f, &task)["result"]["status"], "cancelled");
    assert!(f.client.agent_grants().unwrap().grants.is_empty());
}
