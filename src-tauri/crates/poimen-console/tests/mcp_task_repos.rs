//! `whoami` and `list_spaces` of `poimen mcp` report the repositories of a multi-repo task space
//! (#1438, ADR 0029) from its task record; any other space is reported as before. Against an
//! in-process poimen-server on a temporary socket. Unix-only.
#![cfg(unix)]

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::io::Cursor;
use std::path::Path;

use poimen_client::Client;
use poimen_client::protocol::TerminalCreate;
use poimen_console::mcp;
use poimen_core::multi_task::{TASK_FILE, TaskRecord, TaskRepo};
use poimen_server::{Config, PtyHost, Server};
use serde_json::{Value, json};

struct Fixture {
    _dir: ServerDir,
    client: Client,
    task_space: String,
    plain_space: String,
    terminal: String,
    record: TaskRecord,
}

/// A task folder with two worktree directories and its record, as `multi_task::create` leaves it.
fn task_folder(folder: &Path) -> TaskRecord {
    let repo = |name: &str| TaskRepo {
        owner: "o".into(),
        repo: name.into(),
        path: folder.join(name).display().to_string(),
        branch: "feat/x".into(),
        base: "main".into(),
    };
    let record = TaskRecord {
        name: "x".into(),
        folder: folder.display().to_string(),
        branch: "feat/x".into(),
        repos: vec![repo("api"), repo("app")],
    };
    for r in &record.repos {
        std::fs::create_dir_all(&r.path).unwrap();
    }
    let text = serde_json::to_string(&record).unwrap();
    std::fs::write(folder.join(TASK_FILE), text).unwrap();
    record
}

fn fixture(name: &str) -> Fixture {
    let dir = ServerDir::new(&format!("poimen-mcptr-{name}-"));
    std::fs::create_dir_all(dir.join("task")).unwrap();
    std::fs::create_dir_all(dir.join("plain")).unwrap();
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
    let folder = dir.join("task").canonicalize().unwrap();
    let record = task_folder(&folder);
    let task_space = client
        .create_space("task", &folder.display().to_string())
        .unwrap()
        .id;
    let plain = dir.join("plain").canonicalize().unwrap();
    let plain_space = client
        .create_space("plain", &plain.display().to_string())
        .unwrap()
        .id;
    let terminal = client
        .create_terminal(&TerminalCreate {
            space_id: task_space.clone(),
            name: Some("agent".into()),
            command: Some(vec!["sh".into(), "-c".into(), "sleep 30".into()]),
            ..Default::default()
        })
        .unwrap()
        .id;
    Fixture {
        _dir: dir,
        client,
        task_space,
        plain_space,
        terminal,
        record,
    }
}

fn call(client: &Client, terminal: Option<&str>, name: &str) -> Value {
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": name, "arguments": {}}});
    let events = tempfile::tempdir().unwrap();
    let env = mcp::Env {
        terminal_id: terminal,
        home: None,
        confirm_wait: mcp::CONFIRM_WAIT,
        events_dir: Some(events.path().to_path_buf()),
    };
    let mut out = Vec::new();
    mcp::serve_with(client, &env, Cursor::new(format!("{msg}\n")), &mut out).unwrap();
    let reply: Value = serde_json::from_slice(&out).unwrap();
    reply["result"]["structuredContent"].clone()
}

fn repos_json(record: &TaskRecord) -> Value {
    serde_json::to_value(&record.repos).unwrap()
}

#[test]
fn whoami_names_the_repositories_of_the_task() {
    let f = fixture("whoami");
    let v = call(&f.client, Some(&f.terminal), "whoami");
    assert_eq!(v["space"]["id"], f.task_space.as_str());
    assert_eq!(v["space"]["repos"], repos_json(&f.record));
    let first = &v["space"]["repos"][0];
    assert_eq!(first["owner"], "o");
    assert_eq!(first["repo"], "api");
    assert_eq!(first["path"], f.record.repos[0].path.as_str());
    assert_eq!(first["branch"], "feat/x");
    assert_eq!(first["base"], "main");
}

#[test]
fn list_spaces_adds_repos_only_to_the_task_space() {
    let f = fixture("list");
    let v = call(&f.client, None, "list_spaces");
    let spaces = v["spaces"].as_array().unwrap();
    let by_id = |id: &str| spaces.iter().find(|s| s["id"] == id).unwrap().clone();
    assert_eq!(by_id(&f.task_space)["repos"], repos_json(&f.record));
    let plain = by_id(&f.plain_space);
    assert!(plain.get("repos").is_none(), "{plain}");
    let mut keys: Vec<&str> = plain
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, ["directory", "id", "name", "tabs"]);
}
