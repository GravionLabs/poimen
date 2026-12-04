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
