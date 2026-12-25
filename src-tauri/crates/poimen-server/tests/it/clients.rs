//! Client kinds on `events.subscribe`: a real server on a temp socket, the real client.

use crate::server_dir::ServerDir;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::protocol::{ClientInfo, ClientKind, Event};
use poimen_client::{Client, EventStream};
use poimen_server::{Config, Server};

fn start(name: &str) -> (Client, ServerDir) {
    start_with_queue(name, None)
}

fn start_with_queue(name: &str, queue: Option<usize>) -> (Client, ServerDir) {
    let dir = ServerDir::new(&format!("poimen-clients-{name}-"));
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir
            .join("state")
            .join("server.json")
            .with_file_name("history"),
        scrollback: 1000,
        home: None,
        pty_host: crate::server_dir::pty_host(&dir),
    };
    let server = Server::bind(config.clone()).unwrap();
    if let Some(events) = queue {
        server.set_subscriber_queue(events);
    }
    dir.serve(server);
    (Client::new(&config.socket), dir)
}

fn listen(stream: EventStream) -> Receiver<Event> {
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

fn next_clients(rx: &Receiver<Event>) -> Vec<ClientKind> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let event = rx.recv_timeout(left).expect("clients_changed in time");
        if let Event::ServerClientsChanged { clients } = event {
            return clients;
        }
    }
}

fn info(kind: ClientKind) -> Option<ClientInfo> {
    Some(ClientInfo {
        kind,
        pid: std::process::id(),
    })
}

#[test]
fn ping_lists_connected_kinds_and_events_follow_connect_and_disconnect() {
    let (client, _dir) = start("kinds");
    assert!(client.ping().unwrap().clients.is_empty());

    let watcher = listen(client.subscribe_as(info(ClientKind::Tui)).unwrap());
    assert_eq!(client.ping().unwrap().clients, vec![ClientKind::Tui]);

    let app = client.subscribe_as(info(ClientKind::App)).unwrap();
    assert_eq!(
        next_clients(&watcher),
        vec![ClientKind::App, ClientKind::Tui]
    );
    assert_eq!(
        client.ping().unwrap().clients,
        vec![ClientKind::App, ClientKind::Tui]
    );

    // A subscription without `client` counts as unknown.
    let old = client.subscribe().unwrap();
    assert_eq!(
        next_clients(&watcher),
        vec![ClientKind::App, ClientKind::Tui, ClientKind::Unknown]
    );

    drop(app);
    assert_eq!(
        next_clients(&watcher),
        vec![ClientKind::Tui, ClientKind::Unknown]
    );
    drop(old);
    assert_eq!(next_clients(&watcher), vec![ClientKind::Tui]);
    assert_eq!(client.ping().unwrap().clients, vec![ClientKind::Tui]);
}

#[test]
fn undeclared_subscribers_get_no_clients_changed() {
    let (client, _dir) = start("undeclared");
    // An old client: no `client`. It must stay connected and never see the new event.
    let old = listen(client.subscribe().unwrap());
    let declared = listen(client.subscribe_as(info(ClientKind::Tui)).unwrap());

    let app = client.subscribe_as(info(ClientKind::App)).unwrap();
    assert_eq!(
        next_clients(&declared),
        vec![ClientKind::App, ClientKind::Tui, ClientKind::Unknown]
    );
    drop(app);
    assert_eq!(
        next_clients(&declared),
        vec![ClientKind::Tui, ClientKind::Unknown]
    );

    assert!(old.recv_timeout(Duration::from_millis(500)).is_err());
    // Still subscribed and counted as unknown.
    assert_eq!(
        client.ping().unwrap().clients,
        vec![ClientKind::Tui, ClientKind::Unknown]
    );
}

#[test]
fn a_subscriber_that_never_reads_is_removed_and_the_client_can_subscribe_again() {
    let (client, dir) = start_with_queue("slow", Some(8));
    let log = dir.join("state").join("server.log");
    let removed = || -> Vec<String> {
        std::fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .filter(|l| l.contains("removed the subscriber"))
            .map(str::to_string)
            .collect()
    };
    let space = client
        .create_space("work", &dir.join("state").display().to_string())
        .unwrap()
        .id;
    let mut silent = client.subscribe_as(info(ClientKind::Tui)).unwrap();

    // The socket takes some events before the queue of the subscription fills.
    let mut renames = 0;
    while removed().is_empty() {
        renames += 1;
        assert!(renames < 20_000, "the subscriber was never removed");
        client
            .rename_space(&space, &format!("name {renames}"))
            .unwrap();
    }

    assert_eq!(client.ping().unwrap().clients, Vec::<ClientKind>::new());
    // Its connection is closed: what is left to read ends.
    assert!(silent.by_ref().any(|event| event.is_err()));
    let lines = removed();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("(tui): more than 8 events waited"),
        "{lines:?}"
    );

    let again = listen(client.subscribe_as(info(ClientKind::Tui)).unwrap());
    client.rename_space(&space, "after").unwrap();
    again
        .recv_timeout(Duration::from_secs(10))
        .expect("an event on the new subscription");
}
