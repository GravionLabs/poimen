//! A relay on a loopback port with test machines and devices as its clients.

use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ed25519_dalek::{Signer, SigningKey};
use futures_util::{SinkExt, StreamExt};
use poimen_relay::wire::{
    DEVICE_PATH, MACHINE_PATH, signed_challenge, split_stream_frame, stream_frame,
};
use poimen_relay::{Config, Log};
use serde_json::json;
use tokio::io::AsyncReadExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{Instant, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{WebSocketStream, client_async};

const TOKEN: &str = "relay-token-of-the-test";
/// The safety net of every wait: a condition that does not arrive by then fails the test.
const LIMIT: Duration = Duration::from_secs(5);

type Ws = WebSocketStream<TcpStream>;

/// The relay's log, captured.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Captured {
    fn bytes(&self) -> Vec<u8> {
        self.0.lock().unwrap().clone()
    }
}

struct Relay {
    addr: String,
    log: Captured,
    task: tokio::task::JoinHandle<std::io::Result<()>>,
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn relay_with(config: Config) -> Relay {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let log = Captured::default();
    let task = tokio::spawn(poimen_relay::serve(listener, config, Log::to(log.clone())));
    Relay { addr, log, task }
}

async fn relay() -> Relay {
    relay_with(Config::new(TOKEN)).await
}

async fn connect(relay: &Relay, path: &str) -> Ws {
    let tcp = TcpStream::connect(&relay.addr).await.unwrap();
    let (ws, _) = client_async(format!("ws://{}{path}", relay.addr), tcp)
        .await
        .unwrap();
    ws
}

/// The next text or binary message, skipping pings; `None` when the connection ended.
async fn next(ws: &mut Ws) -> Option<Message> {
    timeout(LIMIT, async {
        loop {
            match ws.next().await {
                Some(Ok(m @ (Message::Text(_) | Message::Binary(_)))) => return Some(m),
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return None,
                Some(Ok(_)) => continue,
            }
        }
    })
    .await
    .expect("the relay answers in time")
}

async fn next_json(ws: &mut Ws) -> serde_json::Value {
    match next(ws).await {
        Some(Message::Text(text)) => serde_json::from_str(&text).unwrap(),
        other => panic!("expected a text frame, got {other:?}"),
    }
}

async fn next_binary(ws: &mut Ws) -> Vec<u8> {
    match next(ws).await {
        Some(Message::Binary(bytes)) => bytes.to_vec(),
        other => panic!("expected a binary frame, got {other:?}"),
    }
}

async fn send_json(ws: &mut Ws, value: serde_json::Value) {
    ws.send(Message::Text(value.to_string().into()))
        .await
        .unwrap();
}

fn key(seed: u8) -> SigningKey {
    SigningKey::from_bytes(&[seed; 32])
}

/// Answers the relay's challenge with `token` and a signature of `signer` for the key `key`.
async fn register_as(
    relay: &Relay,
    token: &str,
    key: &SigningKey,
    signer: &SigningKey,
) -> (Ws, serde_json::Value) {
    let mut ws = connect(relay, MACHINE_PATH).await;
    let challenge = next_json(&mut ws).await;
    assert_eq!(challenge["type"], "challenge");
    let nonce = hex::decode(challenge["nonce"].as_str().unwrap()).unwrap();
    let signature = signer.sign(&signed_challenge(&nonce));
    send_json(
        &mut ws,
        json!({
            "type": "register",
            "token": token,
            "public_key": hex::encode(key.verifying_key().to_bytes()),
            "signature": hex::encode(signature.to_bytes()),
        }),
    )
    .await;
    let answer = next_json(&mut ws).await;
    (ws, answer)
}

async fn machine(relay: &Relay, key: &SigningKey) -> (Ws, String) {
    let (ws, answer) = register_as(relay, TOKEN, key, key).await;
    assert_eq!(answer["type"], "registered", "{answer}");
    (ws, answer["machine"].as_str().unwrap().to_string())
}

async fn device(relay: &Relay, machine: &str, session: &str) -> (Ws, serde_json::Value) {
    let mut ws = connect(relay, DEVICE_PATH).await;
    send_json(
        &mut ws,
        json!({"type": "connect", "machine": machine, "session": session}),
    )
    .await;
    let answer = next_json(&mut ws).await;
    (ws, answer)
}

/// Connects a device and reads the machine's `open`; the stream id.
async fn open_stream(
    relay: &Relay,
    machine_ws: &mut Ws,
    machine: &str,
    session: &str,
) -> (Ws, u32) {
    let (dev, answer) = device(relay, machine, session).await;
    assert_eq!(answer, json!({"type": "connected"}));
    let open = next_json(machine_ws).await;
    assert_eq!(open["type"], "open");
    assert_eq!(open["session"], session);
    (dev, open["stream"].as_u64().unwrap() as u32)
}

#[tokio::test]
async fn frames_pass_between_device_and_machine_unchanged() {
    let relay = relay().await;
    let (mut mach, id) = machine(&relay, &key(1)).await;
    let (mut dev, stream) = open_stream(&relay, &mut mach, &id, "session-1").await;

    let up: Vec<u8> = vec![0, 1, 2, 254, 255, b'x'];
    dev.send(Message::Binary(up.clone().into())).await.unwrap();
    let frame = next_binary(&mut mach).await;
    assert_eq!(split_stream_frame(&frame), Some((stream, &up[..])));

    let down: Vec<u8> = vec![9, 8, 7, 0, 0];
    mach.send(Message::Binary(stream_frame(stream, &down).into()))
        .await
        .unwrap();
    assert_eq!(next_binary(&mut dev).await, down);

    // A second device gets a stream of its own; frames do not cross.
    let (mut dev2, stream2) = open_stream(&relay, &mut mach, &id, "session-2").await;
    assert_ne!(stream, stream2);
    mach.send(Message::Binary(stream_frame(stream2, b"two").into()))
        .await
        .unwrap();
    assert_eq!(next_binary(&mut dev2).await, b"two");

    // The machine hears when a device leaves.
    dev.close(None).await.unwrap();
    assert_eq!(
        next_json(&mut mach).await,
        json!({"type": "close", "stream": stream})
    );
}

#[tokio::test]
async fn machine_with_wrong_or_missing_token_is_refused() {
    let relay = relay().await;
    let (mut ws, answer) = register_as(&relay, "wrong-token", &key(2), &key(2)).await;
    assert_eq!(
        answer,
        json!({"type": "error", "reason": "access token refused"})
    );
    assert!(
        next(&mut ws).await.is_none(),
        "the relay closes the connection"
    );

    let (_ws, answer) = register_as(&relay, "", &key(2), &key(2)).await;
    assert_eq!(
        answer,
        json!({"type": "error", "reason": "access token refused"})
    );

    let mut ws = connect(&relay, MACHINE_PATH).await;
    let challenge = next_json(&mut ws).await;
    let nonce = hex::decode(challenge["nonce"].as_str().unwrap()).unwrap();
    let k = key(2);
    send_json(
        &mut ws,
        json!({
            "type": "register",
            "public_key": hex::encode(k.verifying_key().to_bytes()),
            "signature": hex::encode(k.sign(&signed_challenge(&nonce)).to_bytes()),
        }),
    )
    .await;
    assert_eq!(next_json(&mut ws).await["type"], "error");

    // None of the attempts registered the key.
    let id = poimen_relay::wire::machine_id(&k.verifying_key().to_bytes());
    let (_dev, answer) = device(&relay, &id, "s").await;
    assert_eq!(
        answer,
        json!({"type": "error", "reason": "unknown machine"})
    );
}

#[tokio::test]
async fn device_naming_an_unknown_machine_is_refused() {
    let relay = relay().await;
    let (_mach, _id) = machine(&relay, &key(3)).await;
    let unknown = "0".repeat(64);
    let (mut dev, answer) = device(&relay, &unknown, "s").await;
    assert_eq!(
        answer,
        json!({"type": "error", "reason": "unknown machine"})
    );
    assert!(
        next(&mut dev).await.is_none(),
        "the relay closes the connection"
    );
}

#[tokio::test]
async fn a_second_registration_replaces_the_first_only_after_proof_of_the_key() {
    let relay = relay().await;
    let owner = key(4);
    let (mut first, id) = machine(&relay, &owner).await;

    // Same public key, signed by another key: refused, and the first registration stays.
    let (_impostor, answer) = register_as(&relay, TOKEN, &owner, &key(5)).await;
    assert_eq!(
        answer,
        json!({"type": "error", "reason": "proof of the key failed"})
    );
    let (_dev, _stream) = open_stream(&relay, &mut first, &id, "still-first").await;

    // The same key, proven: the new connection takes the id over and the first one is closed.
    let (mut second, second_id) = machine(&relay, &owner).await;
    assert_eq!(second_id, id);
    assert_eq!(
        next_json(&mut first).await,
        json!({"type": "error", "reason": "replaced by a new registration"})
    );
    assert!(next(&mut first).await.is_none());
    let (_dev, _stream) = open_stream(&relay, &mut second, &id, "now-second").await;
}

#[tokio::test]
async fn payloads_and_session_ids_never_appear_in_the_log() {
    let relay = relay().await;
    let (mut mach, id) = machine(&relay, &key(6)).await;
    let (mut dev, stream) = open_stream(&relay, &mut mach, &id, "SESSION-MARKER-31337").await;
    dev.send(Message::Binary(b"UP-PAYLOAD-MARKER".to_vec().into()))
        .await
        .unwrap();
    next_binary(&mut mach).await;
    mach.send(Message::Binary(
        stream_frame(stream, b"DOWN-PAYLOAD-MARKER").into(),
    ))
    .await
    .unwrap();
    next_binary(&mut dev).await;
    dev.close(None).await.unwrap();
    next_json(&mut mach).await;
    drop(mach);
    let (_late, _) = device(&relay, &"f".repeat(64), "LATE-SESSION-MARKER").await;

    let log = String::from_utf8(relay.log.bytes()).unwrap();
    assert!(
        log.contains(&format!("machine {} registered", &id[..12])),
        "the log was captured: {log}"
    );
    for secret in ["PAYLOAD-MARKER", "SESSION-MARKER", TOKEN] {
        assert!(!log.contains(secret), "{secret} in the log:\n{log}");
    }
}

#[tokio::test]
async fn a_heartbeat_closes_a_half_open_connection_within_the_idle_timeout() {
    let mut config = Config::new(TOKEN);
    config.heartbeat_interval = Duration::from_millis(50);
    config.idle_timeout = Duration::from_millis(400);
    let relay = relay_with(config).await;
    let (mut mach, id) = machine(&relay, &key(7)).await;

    // From here the machine never answers a ping: read the raw socket, as a peer that vanished would
    // (its kernel still accepts the bytes), until the relay closes it.
    let silent_since = Instant::now();
    let raw = mach.get_mut();
    let mut buf = [0u8; 256];
    timeout(LIMIT, async {
        while raw.read(&mut buf).await.is_ok_and(|n| n > 0) {}
    })
    .await
    .expect("the relay closes the silent connection");
    let silent_for = silent_since.elapsed();
    // The relay counts from the registration, a little before `silent_since`.
    assert!(
        silent_for >= Duration::from_millis(200),
        "closed after {silent_for:?}"
    );
    assert!(
        silent_for < Duration::from_secs(2),
        "closed after {silent_for:?}"
    );

    let (_dev, answer) = device(&relay, &id, "s").await;
    assert_eq!(
        answer,
        json!({"type": "error", "reason": "unknown machine"})
    );
}

#[tokio::test]
async fn a_device_frame_over_the_size_limit_closes_the_device() {
    let mut config = Config::new(TOKEN);
    config.max_frame_bytes = 16;
    let relay = relay_with(config).await;
    let (mut mach, id) = machine(&relay, &key(8)).await;
    let (mut dev, stream) = open_stream(&relay, &mut mach, &id, "s").await;
    dev.send(Message::Binary(vec![1u8; 16].into()))
        .await
        .unwrap();
    assert_eq!(
        next_binary(&mut mach).await,
        stream_frame(stream, &[1u8; 16])
    );
    dev.send(Message::Binary(vec![1u8; 17].into()))
        .await
        .unwrap();
    assert!(next(&mut dev).await.is_none());
    assert_eq!(
        next_json(&mut mach).await,
        json!({"type": "close", "stream": stream})
    );
}

#[tokio::test]
async fn connections_over_the_limit_of_one_address_are_refused() {
    let mut config = Config::new(TOKEN);
    config.max_connections_per_ip = 1;
    let relay = relay_with(config).await;
    let (_mach, _id) = machine(&relay, &key(9)).await;
    let tcp = TcpStream::connect(&relay.addr).await.unwrap();
    let refused = client_async(format!("ws://{}{DEVICE_PATH}", relay.addr), tcp).await;
    assert!(refused.is_err());
}

#[tokio::test]
async fn connections_over_the_limit_in_all_are_refused() {
    let mut config = Config::new(TOKEN);
    config.max_connections = 2;
    let relay = relay_with(config).await;
    let (mut mach, id) = machine(&relay, &key(10)).await;
    let (mut dev, stream) = open_stream(&relay, &mut mach, &id, "s").await;
    let tcp = TcpStream::connect(&relay.addr).await.unwrap();
    let refused = client_async(format!("ws://{}{DEVICE_PATH}", relay.addr), tcp).await;
    assert!(refused.is_err());

    // One that ended makes room again.
    dev.close(None).await.unwrap();
    assert_eq!(
        next_json(&mut mach).await,
        json!({"type": "close", "stream": stream})
    );
    let again = async {
        loop {
            let tcp = TcpStream::connect(&relay.addr).await.unwrap();
            let url = format!("ws://{}{DEVICE_PATH}", relay.addr);
            if client_async(url, tcp).await.is_ok() {
                return;
            }
        }
    };
    timeout(LIMIT, again).await.expect("a free slot");
}
