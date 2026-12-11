//! `repos` of `space.create` (#1907, ADR 0029) end to end: a real server on a temp socket with a
//! temp state file and home. Never the user's server, home or config.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use poimen_client::protocol::{
    ErrorCode, Space, SpaceCreate, SpaceCreateResult, SpaceRepo, TrustAnswer,
};
use poimen_client::{Client, ClientError};
use poimen_server::{Config, PtyHost, Server};

struct Env {
    dir: ServerDir,
}

impl Env {
    fn new(name: &str) -> Self {
        let dir = ServerDir::new(&format!("poimen-repos-{name}-"));
        std::fs::create_dir_all(dir.join("home")).unwrap();
        Self { dir }
    }

    /// A server on the socket in `run`, always with the same state file, and a message when it
    /// finished its shutdown.
    fn serve_in(&self, run: &str) -> (Client, Receiver<()>) {
        let state = self.dir.join("state").join("server.json");
        let config = Config {
            socket: self.dir.join(run).join("server.sock"),
            history_dir: state.with_file_name("history"),
            state_file: state,
            scrollback: 1000,
            home: Some(self.dir.join("home")),
            pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
        };
        let server = Server::bind(config.clone()).unwrap();
        let (tx, down) = mpsc::channel();
        server.on_shutdown(move || {
            let _ = tx.send(());
        });
        self.dir.serve(server);
        (Client::new(&config.socket), down)
    }

    /// A task folder; its project file has a layout with a command, so the space needs trust.
    fn task(&self) -> String {
        let folder = self.dir.join("task");
        std::fs::create_dir_all(folder.join(".poimen")).unwrap();
        std::fs::write(
            folder.join(".poimen").join("config.json"),
            r#"{"layout": {"panes": [{"name": "dev", "command": "echo hi"}]}}"#,
        )
        .unwrap();
        folder.display().to_string()
    }
}

fn repo(name: &str) -> SpaceRepo {
    SpaceRepo {
        owner: "acme".into(),
        repo: name.into(),
        path: format!("/tasks/x/{name}"),
        branch: "feat/x".into(),
        base: "main".into(),
    }
}

fn repos_of(spaces: &[Space]) -> Vec<(&str, Vec<SpaceRepo>)> {
    spaces
        .iter()
        .map(|s| (s.name.as_str(), s.repos.clone()))
        .collect()
}

#[test]
fn the_repositories_are_kept_with_the_space_and_survive_the_trust_question_and_a_restart() {
    let env = Env::new("restart");
    let (client, down) = env.serve_in("run");
    let folder = env.task();
    let request = SpaceCreate {
        repos: vec![repo("api"), repo("web")],
        ..SpaceCreate::with_layout("held", &folder)
    };
    let SpaceCreateResult::TrustRequired { trust_required } =
        client.create_space_with(&request).unwrap()
    else {
        panic!("expected the trust question");
    };
    assert_eq!(client.list_spaces().unwrap(), []);
    let SpaceCreateResult::Created(held) = client
        .create_space_with(&SpaceCreate {
            trust: Some(TrustAnswer::Trust {
                hash: trust_required.hash,
            }),
            ..request.clone()
        })
        .unwrap()
    else {
        panic!("expected the space");
    };
    assert_eq!(held.space.repos, [repo("api"), repo("web")]);
    // A space without a layout keeps them too.
    client
        .create_space_with(&SpaceCreate {
            repos: vec![repo("api"), repo("infra")],
            ..SpaceCreate::empty("empty", &folder)
        })
        .unwrap();
    client.create_space("plain", &folder).unwrap();
    let expected = [
        ("held", vec![repo("api"), repo("web")]),
        ("empty", vec![repo("api"), repo("infra")]),
        ("plain", vec![]),
    ];
    assert_eq!(repos_of(&client.list_spaces().unwrap()), expected);

    client.shutdown().unwrap();
    down.recv_timeout(Duration::from_secs(15))
        .expect("the server did not stop");
    // The next server reads the same state file (another socket: Windows keeps the first pipe a
    // while).
    let (client, _down) = env.serve_in("run2");
    assert_eq!(repos_of(&client.list_spaces().unwrap()), expected);
}

#[test]
fn a_malformed_repository_is_refused_and_creates_nothing() {
    let env = Env::new("invalid");
    let (client, _down) = env.serve_in("run");
    let refused = client.create_space_with(&SpaceCreate {
        repos: vec![
            repo("api"),
            SpaceRepo {
                path: String::new(),
                ..repo("web")
            },
        ],
        ..SpaceCreate::empty("bad", env.task())
    });
    match refused {
        Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::InvalidParams),
        other => panic!("{other:?}"),
    }
    assert_eq!(client.list_spaces().unwrap(), []);
}
