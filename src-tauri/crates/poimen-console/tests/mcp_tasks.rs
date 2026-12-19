//! Long waits as MCP tasks (#1301): `tasks/get` and `tasks/cancel` of `poimen mcp` against an
//! in-process poimen-server. Every request is a fresh `serve_with`, as a new process would be.
//! Unix-only.
#![cfg(unix)]

#[path = "support/serve_answered.rs"]
mod serve_answered;
use serve_answered::serve_answered;
#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;

use std::time::Duration;

use poimen_client::Client;
use poimen_client::protocol::{AgentStatus, TerminalCreate};
use poimen_console::mcp::Env;
use poimen_server::{Config, PtyHost, Server};
use serde_json::{Value, json};

struct Fixture {
    dir: ServerDir,
    client: Client,
    space: String,
}

fn agent_status(client: &Client, terminal: &str, seq: u64, status: AgentStatus) {
    client
        .request(
            "terminal.report_agent",
            json!({"terminal_id": terminal, "seq": seq, "status": status, "agent": "claude"}),
        )
        .unwrap();
}

fn fixture(name: &str) -> Fixture {
    let dir = ServerDir::new(&format!("poimen-mcpt-{name}-"));
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let ok = poimen_core::gui_path::command("git")
        .arg("-C")
        .arg(&repo)
        .args(["init", "-q"])
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git init");
    let repo = repo.canonicalize().unwrap();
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
    let space = client
        .create_space("work", &repo.display().to_string())
        .unwrap()
        .id;
    Fixture { dir, client, space }
}

const META: &str = "io.modelcontextprotocol/protocolVersion";
const CAPS: &str = "io.modelcontextprotocol/clientCapabilities";

fn rpc(f: &Fixture, method: &str, params: Value, with_extension: bool) -> Value {
    let env = Env {
        terminal_id: None,
        home: None,
        confirm_wait: Duration::from_secs(30),
        events_dir: Some(f.dir.join("events")),
    };
    let mut params = params;
    params["_meta"] = json!({META: "2026-07-28"});
    if with_extension {
        params["_meta"][CAPS] = json!({"extensions": {"io.modelcontextprotocol/tasks": {}}});
    }
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let mut out = Vec::new();
    serve_answered(&f.client, &env, format!("{msg}\n"), &mut out);
    let line = String::from_utf8(out).unwrap();
    serde_json::from_str(line.lines().next().unwrap()).unwrap()
}

/// A terminal whose agent is working, so a wait on it does not return at once.
fn terminal(f: &Fixture, name: &str) -> String {
    let id = plain_terminal(f, name);
    agent_status(&f.client, &id, 1, AgentStatus::Working);
    id
}

fn plain_terminal(f: &Fixture, name: &str) -> String {
    f.client
        .create_terminal(&TerminalCreate {
            space_id: f.space.clone(),
            name: Some(name.into()),
            command: Some(vec!["sh".into(), "-c".into(), "sleep 60".into()]),
            ..Default::default()
        })
        .unwrap()
        .id
}

fn start_wait(f: &Fixture, tool: &str, args: Value) -> String {
    let r = rpc(
        f,
        "tools/call",
        json!({"name": tool, "arguments": args}),
        true,
    );
    assert_eq!(r["result"]["resultType"], "task", "{r}");
    assert_eq!(r["result"]["status"], "working");
    r["result"]["taskId"].as_str().unwrap().to_string()
}

fn get(f: &Fixture, task: &str) -> Value {
    rpc(f, "tasks/get", json!({"taskId": task}), true)["result"].clone()
}

#[test]
fn discover_declares_the_extension() {
    let f = fixture("discover");
    let r = rpc(&f, "server/discover", json!({}), false);
    assert_eq!(
        r["result"]["capabilities"]["extensions"]["io.modelcontextprotocol/tasks"],
        json!({})
    );
}

#[test]
fn without_the_extension_the_wait_is_held_as_before() {
    let f = fixture("plain");
    let t = terminal(&f, "w");
    let r = rpc(
        &f,
        "tools/call",
        json!({"name": "wait_agent", "arguments": {"terminal": t, "timeout_s": 0}}),
        false,
    );
    assert_eq!(r["result"]["resultType"], "complete");
    assert_eq!(r["result"]["structuredContent"]["timed_out"], true);
}

#[test]
fn wait_agent_is_working_until_the_agent_is_done() {
    let f = fixture("agent");
    let t = terminal(&f, "w");
    let task = start_wait(&f, "wait_agent", json!({"terminal": t, "timeout_s": 600}));
    let r = get(&f, &task);
    assert_eq!(r["status"], "working");
    assert_eq!(r["resultType"], "complete");
    agent_status(&f.client, &t, 2, AgentStatus::Done);
    // A second process answers from the id alone.
    let r = get(&f, &task);
    assert_eq!(r["status"], "completed", "{r}");
    assert_eq!(r["result"]["structuredContent"]["status"], "done");
    assert_eq!(r["result"]["structuredContent"]["timed_out"], false);
}

#[test]
fn wait_any_completes_with_the_fired_target() {
    let f = fixture("any");
    let (a, b) = (terminal(&f, "a"), terminal(&f, "b"));
    let task = start_wait(
        &f,
        "wait_any",
        json!({"terminals": [a, b], "timeout_s": 600}),
    );
    assert_eq!(get(&f, &task)["status"], "working");
    agent_status(&f.client, &b, 2, AgentStatus::Done);
    let r = get(&f, &task);
    assert_eq!(r["status"], "completed", "{r}");
    assert_eq!(r["result"]["structuredContent"]["fired"]["terminal"], b);
}

#[test]
fn a_wait_past_its_deadline_completes_with_the_timeout() {
    let f = fixture("late");
    let t = terminal(&f, "w");
    let task = start_wait(&f, "wait_agent", json!({"terminal": t, "timeout_s": 0}));
    let r = get(&f, &task);
    assert_eq!(r["status"], "completed", "{r}");
    assert_eq!(r["result"]["structuredContent"]["timed_out"], true);
}

#[test]
fn a_bad_argument_fails_the_task_with_the_reason() {
    let f = fixture("bad");
    let task = start_wait(&f, "wait_agent", json!({}));
    let r = get(&f, &task);
    assert_eq!(r["status"], "failed");
    assert!(r.get("result").is_none(), "a failed task has no result");
    assert!(!r["statusMessage"].as_str().unwrap().is_empty());
    assert_eq!(r["error"]["message"], r["statusMessage"]);
}

#[test]
fn an_unknown_terminal_fails_the_task() {
    let f = fixture("unknown");
    let task = start_wait(
        &f,
        "wait_agent",
        json!({"terminal": "t-none", "timeout_s": 600}),
    );
    let r = get(&f, &task);
    assert_eq!(r["status"], "failed");
    assert!(!r["statusMessage"].as_str().unwrap().is_empty());
}

#[test]
fn cancel_ends_the_wait_and_leaves_the_terminal_running() {
    let f = fixture("cancel");
    let t = terminal(&f, "w");
    let task = start_wait(&f, "wait_agent", json!({"terminal": t, "timeout_s": 600}));
    let r = rpc(&f, "tasks/cancel", json!({"taskId": task}), true);
    assert_eq!(r["result"]["resultType"], "complete");
    assert_eq!(r["result"]["status"], "cancelled");
    let cancelled = r["result"]["taskId"].as_str().unwrap().to_string();
    // A later poll, from a fresh process, answers cancelled and stays cancelled.
    assert_eq!(get(&f, &cancelled)["status"], "cancelled");
    assert_eq!(get(&f, &cancelled)["status"], "cancelled");
    let listed = f.client.list_terminals(None).unwrap();
    assert!(listed.iter().any(|x| x.id == t), "the terminal stays");
}

#[test]
fn tasks_methods_need_the_extension_and_a_known_id() {
    let f = fixture("errors");
    let r = rpc(&f, "tasks/get", json!({"taskId": "x"}), false);
    assert_eq!(r["error"]["code"], -32021);
    let r = rpc(&f, "tasks/get", json!({"taskId": "x"}), true);
    assert_eq!(r["error"]["code"], -32602);
    let r = rpc(&f, "tasks/cancel", json!({"taskId": "x"}), true);
    assert_eq!(r["error"]["code"], -32602);
}
