use super::*;
use crate::test_dir::server_dir::ServerDir;
use crate::{Config, PtyHost, Server};

/// The streams of a server without paired devices, and the directory that ends the server.
fn streams(name: &str) -> (Streams, ServerDir) {
    let dir = ServerDir::new(&format!("poimen-streams-{name}-"));
    let server = Server::bind(Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: None,
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    })
    .unwrap();
    let link = server.devices();
    dir.serve(server);
    let (data, _) = mpsc::channel(1);
    let (ended, _) = mpsc::unbounded_channel();
    let key = StaticKey::generate().unwrap();
    (Streams::new(link, key, data, ended), dir)
}

#[tokio::test(start_paused = true)]
async fn a_stream_without_a_first_message_ends_after_the_deadline() {
    let (mut streams, _dir) = streams("deadline");
    assert_eq!(streams.deadline(), None);
    streams.open(1, "a");
    tokio::time::advance(Duration::from_secs(4)).await;
    streams.open(2, "b");
    assert_eq!(streams.expire(), []);

    tokio::time::advance(Duration::from_secs(6)).await;
    assert_eq!(streams.expire(), [Out::Close(1)]);
    tokio::time::advance(Duration::from_secs(4)).await;
    assert_eq!(streams.expire(), [Out::Close(2)]);
    assert_eq!(streams.deadline(), None);
}

#[tokio::test(start_paused = true)]
async fn waiting_streams_are_few_and_the_oldest_makes_room() {
    let (mut streams, _dir) = streams("room");
    // The highest id first: age decides, not the id.
    let ids: Vec<StreamId> = (0..MAX_HANDSHAKES as StreamId).rev().collect();
    for id in &ids {
        assert_eq!(streams.open(*id, "s"), []);
    }
    assert_eq!(streams.open(1000, "s"), [Out::Close(ids[0])]);
    assert_eq!(streams.open(1001, "s"), [Out::Close(ids[1])]);
    assert_eq!(streams.entries.len(), MAX_HANDSHAKES);
}
