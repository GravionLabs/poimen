//! `space.set_status` and `status` of `space.create` (#1374, ADR 0028) end to end: a real server
//! on a temp socket with a temp state file and home. Never the user's server, home or config.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use poimen_client::protocol::{ErrorCode, Event, Space, SpaceCreate};
use poimen_client::{Client, ClientError};
use poimen_server::{Config, PtyHost, Server};

struct Env {
    dir: ServerDir,
}

impl Env {
    fn new(name: &str) -> Self {
        let dir = ServerDir::new(&format!("poimen-status-{name}-"));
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

    fn cwd(&self) -> String {
        self.dir.join("home").display().to_string()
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

/// The spaces of the `space.changed` events that arrive within a short while.
fn changed(rx: &Receiver<Event>) -> Vec<Space> {
    let mut spaces = Vec::new();
    while let Ok(event) = rx.recv_timeout(Duration::from_millis(300)) {
        if let Event::SpaceChanged { space } = event {
            spaces.push(space);
        }
    }
    spaces
}

/// The names of lane `status` in rank order.
fn lane(spaces: &[Space], status: &str) -> Vec<String> {
    let mut lane: Vec<&Space> = spaces
        .iter()
        .filter(|s| s.status.as_deref() == Some(status))
        .collect();
    lane.sort_by_key(|s| s.status_order);
    lane.iter().map(|s| s.name.clone()).collect()
}

fn invalid_params(result: Result<impl std::fmt::Debug, ClientError>) {
    match result {
        Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::InvalidParams),
        other => panic!("{other:?}"),
    }
}

#[test]
fn set_status_moves_a_space_publishes_it_and_survives_a_restart() {
    let env = Env::new("roundtrip");
    let (client, down) = env.serve_in("run");
    let cwd = env.cwd();
    let a = client.create_space("a", &cwd).unwrap();
    let b = client.create_space("b", &cwd).unwrap();
    client
        .create_space_with(&SpaceCreate {
            status: Some("in-progress".into()),
            ..SpaceCreate::empty("c", &cwd)
        })
        .unwrap();
    let rx = events(&client);

    // A space that was never placed has no status: the default lane of the client.
    assert_eq!(a.status, None);
    let spaces = client.list_spaces().unwrap();
    assert_eq!(lane(&spaces, "in-progress"), ["c"]);

    let moved = client.set_space_status(&a.id, "in-progress", None).unwrap();
    assert_eq!(moved.status.as_deref(), Some("in-progress"));
    assert!(moved.status_order.is_some());
    assert_eq!(changed(&rx), std::slice::from_ref(&moved));
    let moved = client
        .set_space_status(&b.id, "in-progress", Some(&a.id))
        .unwrap();
    assert_eq!(changed(&rx), [moved]);
    let spaces = client.list_spaces().unwrap();
    assert_eq!(lane(&spaces, "in-progress"), ["c", "b", "a"]);
    // The name, tabs and the rest of the space stay as they were.
    let a_now = spaces.iter().find(|s| s.id == a.id).unwrap();
    assert_eq!(
        (&a_now.name, &a_now.cwd, &a_now.tabs),
        (&a.name, &a.cwd, &a.tabs)
    );

    // A lane the server never heard of is fine; only the form of the id is checked.
    client.set_space_status(&b.id, "my-lane-2", None).unwrap();
    invalid_params(client.set_space_status(&b.id, "In Review", None));
    invalid_params(client.set_space_status(&b.id, "", None));
    invalid_params(client.create_space_with(&SpaceCreate {
        status: Some("Todo".into()),
        ..SpaceCreate::empty("bad", &cwd)
    }));
    match client.set_space_status("s999", "todo", None) {
        Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::NotFound),
        other => panic!("{other:?}"),
    }
    let before = client.list_spaces().unwrap();

    client.shutdown().unwrap();
    down.recv_timeout(Duration::from_secs(15))
        .expect("the server did not stop");
    // The next server reads the same state file (another socket: Windows keeps the first pipe a
    // while).
    let (client, _down) = env.serve_in("run2");
    let after = client.list_spaces().unwrap();
    assert_eq!(after, before);
    assert_eq!(lane(&after, "in-progress"), ["c", "a"]);
    assert_eq!(lane(&after, "my-lane-2"), ["b"]);
    assert_eq!(after.iter().filter(|s| s.name == "bad").count(), 0);
}
