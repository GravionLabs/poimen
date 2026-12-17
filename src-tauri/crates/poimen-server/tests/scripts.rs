//! `scripts.list`, `scripts.read` and `scripts.changed` (#1097): the project scripts of a space's
//! repository on the server's machine, read with the `agent-scripts` library.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use poimen_client::protocol::{ErrorCode, Event};
use poimen_client::{Client, ClientError};
use poimen_server::{Config, PtyHost, Server};

const LONG: Duration = Duration::from_secs(15);
const VALID: &str =
    "---\nname: review\ndescription: Review it\nharness: claude\n---\nReview {selection}\n";

struct Env {
    _dir: ServerDir,
    client: Client,
    /// The repository of the space.
    repo: PathBuf,
    /// A repository with no space.
    other: PathBuf,
}

impl Env {
    fn new() -> Self {
        let dir = ServerDir::new("poimen-scripts-");
        let base = dir.canonicalize().unwrap();
        let (repo, other) = (base.join("repo"), base.join("other"));
        for r in [&repo, &other] {
            std::fs::create_dir_all(r.join(".git")).unwrap();
            std::fs::create_dir_all(r.join(".agents/scripts")).unwrap();
        }
        std::fs::create_dir_all(repo.join("sub")).unwrap();
        std::fs::write(repo.join(".agents/scripts/review.md"), VALID).unwrap();
        std::fs::write(repo.join(".agents/scripts/broken.md"), "no frontmatter\n").unwrap();
        std::fs::write(repo.join("secret.md"), VALID).unwrap();
        std::fs::write(other.join(".agents/scripts/x.md"), VALID).unwrap();
        let config = Config {
            socket: dir.join("run").join("server.sock"),
            state_file: dir.join("state").join("server.json"),
            history_dir: dir.join("state").join("history"),
            scrollback: 1000,
            home: None,
            pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
        };
        dir.serve(Server::bind(config.clone()).expect("bind"));
        let client = Client::new(&config.socket);
        // The space lives in a subdirectory: its root is the repository's.
        client
            .create_space("api", &repo.join("sub").display().to_string())
            .unwrap();
        Self {
            _dir: dir,
            client,
            repo,
            other,
        }
    }

    fn root(&self) -> String {
        self.repo.display().to_string()
    }
}

fn refused(result: Result<impl std::fmt::Debug, ClientError>) -> String {
    match result {
        Err(ClientError::Server {
            code: ErrorCode::InvalidParams,
            message,
        }) => message,
        other => panic!("expected invalid_params, got {other:?}"),
    }
}

fn events(client: &Client) -> Receiver<Event> {
    let stream = client.subscribe().unwrap();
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

/// Waits for `scripts.changed` of `root`, skipping other events.
fn changed(rx: &Receiver<Event>, root: &str) {
    let deadline = std::time::Instant::now() + LONG;
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match rx.recv_timeout(left) {
            Ok(Event::ScriptsChanged { root: r }) if r == root => return,
            Ok(_) => {}
            Err(e) => panic!("no scripts.changed for {root}: {e}"),
        }
    }
}

#[test]
fn the_scripts_of_a_space_repository_are_listed_valid_and_invalid() {
    let env = Env::new();
    let from_sub = env
        .client
        .scripts_list(&env.repo.join("sub").display().to_string())
        .unwrap();
    assert_eq!(from_sub.root, env.root());
    let list = env.client.scripts_list(&env.root()).unwrap();
    assert!(list.dir_exists);
    let names: Vec<_> = list.scripts.iter().map(|s| s.file_name.as_str()).collect();
    assert_eq!(names, ["broken.md", "review.md"]);
    let review = &list.scripts[1];
    assert_eq!(review.name, "review");
    assert_eq!(review.path, ".agents/scripts/review.md");
    assert_eq!(review.harness.as_deref(), Some("claude"));
    assert!(review.errors.is_empty() && review.uses_selection);
    assert_eq!(review.sha256, poimen_core::trust::sha256_hex(VALID));
    assert!(
        !list.scripts[0].errors.is_empty(),
        "the reason of the invalid file"
    );
}

#[test]
fn a_read_gives_frontmatter_prompt_and_hash_of_one_read() {
    let env = Env::new();
    let read = env
        .client
        .scripts_read(&env.root(), ".agents/scripts/review.md")
        .unwrap();
    assert_eq!(read.root, env.root());
    assert_eq!(
        read.frontmatter,
        "name: review\ndescription: Review it\nharness: claude\n"
    );
    assert_eq!(read.prompt, "Review {selection}\n");
    assert_eq!(read.script.sha256, poimen_core::trust::sha256_hex(VALID));
    assert_eq!(read.script.name, "review");
}

#[test]
fn a_root_without_a_space_and_a_path_outside_the_scripts_are_refused() {
    let env = Env::new();
    let other = env.other.display().to_string();
    let message = refused(env.client.scripts_list(&other));
    assert!(
        message.contains("not the repository of a space"),
        "{message}"
    );
    refused(env.client.scripts_read(&other, ".agents/scripts/x.md"));
    for path in [
        "secret.md",
        ".agents/scripts/../../secret.md",
        "/etc/passwd",
        ".agents/scripts/missing.md",
    ] {
        refused(env.client.scripts_read(&env.root(), path));
    }
}

#[test]
fn a_changed_file_of_a_listed_root_publishes_scripts_changed() {
    let env = Env::new();
    let rx = events(&env.client);
    env.client.scripts_list(&env.root()).unwrap();
    std::fs::write(env.repo.join(".agents/scripts/new.md"), VALID).unwrap();
    changed(&rx, &env.root());
}

/// Waits for `scripts.safe_output_added`, skipping other events.
fn added(rx: &Receiver<Event>) -> (String, poimen_client::protocol::SafeOutputItem) {
    let deadline = std::time::Instant::now() + LONG;
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match rx.recv_timeout(left) {
            Ok(Event::SafeOutputAdded { run, item }) => return (run, item),
            Ok(_) => {}
            Err(e) => panic!("no scripts.safe_output_added: {e}"),
        }
    }
}

#[test]
fn a_call_of_the_safe_output_server_becomes_an_item_of_the_run_with_an_event() {
    let env = Env::new();
    let rx = events(&env.client);
    let socket = env.client.socket().to_owned();
    let start = serde_json::json!({"run": "r1", "workflow": "/r/.github/workflows/triage.md",
        "repository": "acme/app", "number": 12,
        "declared": [{"kind": "add_comment", "max": 1}], "unsupported": ["update-issue"]});
    env.client
        .request("scripts.safe_outputs_start", start.clone())
        .unwrap();
    let again = env.client.request("scripts.safe_outputs_start", start);
    assert!(
        matches!(
            again,
            Err(ClientError::Server {
                code: ErrorCode::Conflict,
                ..
            })
        ),
        "{again:?}"
    );

    let sink = poimen_server::safe_outputs::connect("r1".into(), env.repo.clone(), socket);
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"add_comment","arguments":{"body":"Looks like a crash"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"add_comment","arguments":{"body":"Again"}}}"#,
        "\n",
    );
    let mut out = Vec::new();
    poimen_server::safe_outputs::serve(&sink, input.as_bytes(), &mut out).unwrap();
    let answers: Vec<serde_json::Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(answers[0]["result"]["tools"][0]["name"], "add_comment");
    assert_eq!(answers[0]["result"]["tools"].as_array().unwrap().len(), 1);
    assert_eq!(answers[1]["result"]["isError"], false);
    assert_eq!(answers[2]["result"]["isError"], true);
    assert_eq!(
        answers[2]["result"]["content"][0]["text"],
        "add_comment: the workflow allows at most 1 per run"
    );

    let (run, item) = added(&rx);
    assert_eq!(run, "r1");
    assert_eq!(item.number, Some(12));
    assert_eq!(item.body.as_deref(), Some("Looks like a crash"));
    let listed = env
        .client
        .request(
            "scripts.safe_outputs_list",
            serde_json::json!({"run": "r1"}),
        )
        .unwrap();
    assert_eq!(listed[0]["items"].as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["items"][0]["repository"], "acme/app");
    assert_eq!(
        listed[0]["unsupported"],
        serde_json::json!(["update-issue"])
    );
    let unknown = env.client.request(
        "scripts.safe_output_add",
        serde_json::json!({"run": "nope", "tool": "add_comment", "arguments": {}}),
    );
    assert!(
        matches!(
            unknown,
            Err(ClientError::Server {
                code: ErrorCode::NotFound,
                ..
            })
        ),
        "{unknown:?}"
    );
}
