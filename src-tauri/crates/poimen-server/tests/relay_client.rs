//! The relay client of ADR 0037 over a real server and an in-process relay: a paired phone
//! reaches `ping` and the listings through the relay with a Noise `IK` session, an unpaired key
//! is closed, a revoke ends a session at once, the server comes back after the relay dropped,
//! and every payload the relay carries for the server is ciphertext. A phone pairs through the
//! relay on a `pair:<offer id>` stream, and a pairing stream of no open offer is closed.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use poimen_client::Client;
use poimen_link::{
    CheckCode, PairingError, PairingOffer, PublicKey, Session, StaticKey, pair_as_device,
    start_session,
};
use poimen_protocol::{ClientInfo, ClientKind, DevicePairOffer, Event};
use poimen_relay::wire::DEVICE_PATH;
use poimen_relay::{Config as RelayConfig, Log};
use poimen_server::{Config, DeviceLink, PtyHost, Server};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{oneshot, watch};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{WebSocketStream, client_async};

const TOKEN: &str = "relay-token-of-the-test";
/// The safety net of every wait: the server reads the setting every 2 s and backs off 1 s first.
const LIMIT: Duration = Duration::from_secs(20);

/// The relay's log lines, with a counter that changes on every write.
#[derive(Clone)]
struct Captured {
    text: Arc<Mutex<String>>,
    changed: Arc<watch::Sender<usize>>,
}

impl Captured {
    fn new() -> Self {
        Self {
            text: Arc::default(),
            changed: Arc::new(watch::channel(0).0),
        }
    }

    fn count(&self, needle: &str) -> usize {
        self.text.lock().unwrap().matches(needle).count()
    }

    /// Waits until `needle` was logged `times` times.
    async fn wait_for(&self, needle: &str, times: usize) {
        let mut changed = self.changed.subscribe();
        let waited = timeout(LIMIT, changed.wait_for(|_| self.count(needle) >= times)).await;
        assert!(
            waited.is_ok(),
            "the relay did not log {needle:?} {times} times:\n{}",
            self.text.lock().unwrap()
        );
    }
}

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.text
            .lock()
            .unwrap()
            .push_str(&String::from_utf8_lossy(buf));
        self.changed.send_modify(|n| *n += 1);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A relay on a thread and runtime of its own: dropping it ends every connection it holds, as
/// a relay that goes away does.
struct Relay {
    addr: String,
    log: Captured,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Relay {
    fn start(addr: &str) -> Self {
        let log = Captured::new();
        let (stop, stopped) = oneshot::channel::<()>();
        let (bound, bound_rx) = std::sync::mpsc::channel();
        let (addr, relay_log) = (addr.to_string(), log.clone());
        let thread = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async move {
                let listener = TcpListener::bind(&addr).await.unwrap();
                bound
                    .send(listener.local_addr().unwrap().to_string())
                    .unwrap();
                let mut config = RelayConfig::new(TOKEN);
                // Every client of a test comes from one address.
                config.max_connections_per_ip = 200;
                let serve = poimen_relay::serve(listener, config, Log::to(relay_log));
                tokio::select! {
                    _ = serve => {}
                    _ = stopped => {}
                }
            });
            // Dropping the runtime drops every connection task of the relay.
        });
        Self {
            addr: bound_rx.recv().unwrap(),
            log,
            stop: Some(stop),
            thread: Some(thread),
        }
    }

    fn url(&self) -> String {
        format!("ws://{}", self.addr)
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Running {
    client: Client,
    devices: DeviceLink,
    home: PathBuf,
    _dir: ServerDir,
}

/// A server whose user config points at `relay`, with the token file of mode 0600.
fn start(name: &str, relay: &Relay) -> Running {
    let dir = ServerDir::new(&format!("poimen-relay-client-{name}-"));
    let home = dir.join("home");
    let token_file = home.join("relay-token");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(&token_file, TOKEN).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&token_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    write_config(&home, Some(&relay.url()));
    let state_file = dir.join("state").join("server.json");
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: state_file.clone(),
        history_dir: state_file.with_file_name("history"),
        scrollback: 1000,
        home: Some(home.clone()),
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    let server = Server::bind(config.clone()).unwrap();
    let devices = server.devices();
    dir.serve(server);
    Running {
        client: Client::new(&config.socket),
        devices,
        home,
        _dir: dir,
    }
}

/// The user config with `relay.url` set to `url`, or without it.
fn write_config(home: &Path, url: Option<&str>) {
    let relay = match url {
        Some(url) => json!({ "url": url, "tokenFile": "~/relay-token" }),
        None => json!({ "tokenFile": "~/relay-token" }),
    };
    let path = poimen_core::settings::config_path(home);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, json!({ "relay": relay }).to_string()).unwrap();
}

/// The short machine id the relay logs.
fn logged_id(running: &Running) -> String {
    let id = running.devices.relay_machine_id().unwrap();
    format!("machine {}", &id[..12])
}

/// A phone: its WebSocket to the relay, its session, and every payload it received as is.
struct Phone {
    ws: WebSocketStream<TcpStream>,
    session: Session,
    received: Vec<Vec<u8>>,
    pending: Vec<u8>,
}

/// Connects a device with `key` to the server's machine; `Err` with the relay's or the server's
/// refusal.
async fn connect_phone(
    relay: &Relay,
    machine: &str,
    key: &StaticKey,
    server: &PublicKey,
) -> Result<Phone, String> {
    let tcp = TcpStream::connect(&relay.addr).await.unwrap();
    let (mut ws, _) = client_async(format!("ws://{}{DEVICE_PATH}", relay.addr), tcp)
        .await
        .unwrap();
    let connect = json!({ "type": "connect", "machine": machine, "session": "test" });
    ws.send(Message::Text(connect.to_string().into()))
        .await
        .unwrap();
    match next(&mut ws).await {
        Some(Message::Text(text)) if text.contains("\"connected\"") => {}
        other => return Err(format!("the relay refused: {other:?}")),
    }
    let (start, first) = start_session(key, server).unwrap();
    ws.send(Message::Binary(first.into())).await.unwrap();
    let answer = match next(&mut ws).await {
        Some(Message::Binary(answer)) => answer,
        other => return Err(format!("no session answer: {other:?}")),
    };
    let session = start.finish(&answer).map_err(|e| e.to_string())?;
    Ok(Phone {
        ws,
        session,
        received: vec![answer.to_vec()],
        pending: Vec::new(),
    })
}

/// The next text or binary message; `None` when the connection ended.
async fn next(ws: &mut WebSocketStream<TcpStream>) -> Option<Message> {
    timeout(LIMIT, async {
        loop {
            match ws.next().await {
                Some(Ok(m @ (Message::Text(_) | Message::Binary(_)))) => return Some(m),
                Some(Ok(Message::Close(_)) | Err(_)) | None => return None,
                Some(Ok(_)) => continue,
            }
        }
    })
    .await
    .expect("the relay answers in time")
}

impl Phone {
    /// Sends one request and reads its answer line; `None` when the connection ended.
    async fn ask(&mut self, method: &str) -> Option<Value> {
        let line = json!({ "id": "1", "method": method, "params": {} }).to_string() + "\n";
        for message in self.session.seal(line.as_bytes()).unwrap() {
            self.ws.send(Message::Binary(message.into())).await.ok()?;
        }
        loop {
            if let Some(end) = self.pending.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.pending.drain(..=end).collect();
                return Some(serde_json::from_slice(&line).unwrap());
            }
            let Message::Binary(payload) = next(&mut self.ws).await? else {
                panic!("a text frame on an open session");
            };
            self.received.push(payload.to_vec());
            let plaintext = self.session.open(&payload).unwrap();
            self.pending.extend(plaintext);
        }
    }

    /// Whether the relay closed the phone's connection without sending anything more.
    async fn closed(&mut self) -> bool {
        next(&mut self.ws).await.is_none()
    }
}

fn pair(running: &Running) -> StaticKey {
    let key = StaticKey::generate().unwrap();
    running.devices.pair("phone", key.public()).unwrap();
    key
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paired_device_reaches_ping_and_listing_and_the_relay_carries_only_ciphertext() {
    let relay = Relay::start("127.0.0.1:0");
    let running = start("paired", &relay);
    let key = pair(&running);
    relay
        .log
        .wait_for(&format!("{} registered", logged_id(&running)), 1)
        .await;
    let machine = running.devices.relay_machine_id().unwrap();
    let server = running.devices.server_public_key().unwrap();

    let mut phone = connect_phone(&relay, &machine, &key, &server)
        .await
        .unwrap();
    let ping = phone.ask("ping").await.unwrap();
    assert_eq!(
        ping["result"]["protocol"],
        json!(poimen_protocol::PROTOCOL_VERSION)
    );
    let spaces = phone.ask("space.list").await.unwrap();
    assert!(spaces["result"]["spaces"].is_array(), "{spaces}");
    let terminals = phone.ask("terminal.list").await.unwrap();
    assert!(terminals["result"]["terminals"].is_array(), "{terminals}");
    // The device's list still holds: input is refused through the relay as on any device link.
    let refused = phone.ask("terminal.input").await.unwrap();
    assert_eq!(refused["error"]["code"], "not_allowed");

    // What the relay carried for the server is ciphertext: no method, field or value of the
    // answers in the clear.
    assert!(phone.received.len() >= 5);
    for payload in &phone.received {
        let text = String::from_utf8_lossy(payload);
        for plaintext in [
            "ping",
            "space",
            "terminal",
            "protocol",
            "result",
            "\"id\"",
            "not_allowed",
        ] {
            assert!(
                !text.contains(plaintext),
                "{plaintext} crossed in the clear"
            );
        }
    }
    // The relay logs no payload either.
    assert_eq!(relay.log.count("ping"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unpaired_key_is_closed_without_an_answer() {
    let relay = Relay::start("127.0.0.1:0");
    let running = start("unpaired", &relay);
    pair(&running);
    relay
        .log
        .wait_for(&format!("{} registered", logged_id(&running)), 1)
        .await;
    let machine = running.devices.relay_machine_id().unwrap();
    let server = running.devices.server_public_key().unwrap();

    let stranger = StaticKey::generate().unwrap();
    let refused = connect_phone(&relay, &machine, &stranger, &server).await;
    assert_eq!(refused.err(), Some("no session answer: None".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn streams_that_stay_silent_do_not_lock_a_paired_device_out() {
    let relay = Relay::start("127.0.0.1:0");
    let running = start("silent", &relay);
    let key = pair(&running);
    relay.log.wait_for(&logged_id(&running), 1).await;
    let machine = running.devices.relay_machine_id().unwrap();
    let mut silent = Vec::new();
    for _ in 0..80 {
        let tcp = TcpStream::connect(&relay.addr).await.unwrap();
        let url = format!("ws://{}{DEVICE_PATH}", relay.addr);
        let (mut ws, _) = client_async(url, tcp).await.unwrap();
        let connect = json!({ "type": "connect", "machine": machine, "session": "s" });
        ws.send(Message::Text(connect.to_string().into()))
            .await
            .unwrap();
        next(&mut ws).await;
        silent.push(ws);
    }
    let server = running.devices.server_public_key().unwrap();
    let mut phone = connect_phone(&relay, &machine, &key, &server)
        .await
        .unwrap();
    assert!(phone.ask("ping").await.unwrap()["error"].is_null());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revoke_closes_the_session_at_once() {
    let relay = Relay::start("127.0.0.1:0");
    let running = start("revoke", &relay);
    let key = pair(&running);
    // A second device keeps the relay connection wanted after the revoke.
    pair(&running);
    relay
        .log
        .wait_for(&format!("{} registered", logged_id(&running)), 1)
        .await;
    let machine = running.devices.relay_machine_id().unwrap();
    let server = running.devices.server_public_key().unwrap();
    let mut phone = connect_phone(&relay, &machine, &key, &server)
        .await
        .unwrap();
    assert!(phone.ask("ping").await.is_some());

    let listed = running.client.request("device.list", json!({})).unwrap();
    let id = listed["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["public_key"] == json!(key.public().to_base64()))
        .unwrap()["id"]
        .clone();
    let revoked = running
        .client
        .request("device.revoke", json!({ "id": id }))
        .unwrap();
    assert_eq!(revoked["closed"], 1);
    assert!(phone.closed().await, "the session ended with the revoke");
    // A new session of the revoked key is refused as any unpaired one.
    let again = connect_phone(&relay, &machine, &key, &server).await;
    assert!(again.is_err());
}

/// The lists of subscribed client kinds the server announces to a local app, as they come.
fn watch_clients(running: &Running) -> tokio::sync::mpsc::UnboundedReceiver<Vec<ClientKind>> {
    let events = running
        .client
        .subscribe_as(Some(ClientInfo {
            kind: ClientKind::App,
            pid: std::process::id(),
        }))
        .unwrap();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || {
        for event in events {
            let Ok(event) = event else { return };
            if let Event::ServerClientsChanged { clients } = event
                && tx.send(clients).is_err()
            {
                return;
            }
        }
    });
    rx
}

async fn next_clients(
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<Vec<ClientKind>>,
) -> Vec<ClientKind> {
    timeout(LIMIT, rx.recv())
        .await
        .expect("the server announces the clients in time")
        .expect("the local subscription lives")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stream_the_relay_closes_ends_the_device_connection_of_the_server() {
    let relay = Relay::start("127.0.0.1:0");
    let running = start("stream-closed", &relay);
    let key = pair(&running);
    relay
        .log
        .wait_for(&format!("{} registered", logged_id(&running)), 1)
        .await;
    let machine = running.devices.relay_machine_id().unwrap();
    let server = running.devices.server_public_key().unwrap();
    let mut clients = watch_clients(&running);

    let mut phone = connect_phone(&relay, &machine, &key, &server)
        .await
        .unwrap();
    let subscribed = phone.ask("events.subscribe").await.unwrap();
    assert_eq!(subscribed["result"], json!({ "subscribed": true }));
    assert_eq!(
        next_clients(&mut clients).await,
        vec![ClientKind::App, ClientKind::Unknown]
    );

    // The phone goes away: the relay closes its stream, and the server's connection of the device
    // ends with it, its subscription too (on every platform, also where a pipe has no shutdown).
    phone.ws.close(None).await.unwrap();
    assert_eq!(next_clients(&mut clients).await, vec![ClientKind::App]);
}

#[tokio::test(flavor = "multi_thread")]
async fn after_the_relay_dropped_the_server_reconnects() {
    let relay = Relay::start("127.0.0.1:0");
    let running = start("reconnect", &relay);
    let key = pair(&running);
    let registered = format!("{} registered", logged_id(&running));
    relay.log.wait_for(&registered, 1).await;
    let addr = relay.addr.clone();
    drop(relay);

    let relay = Relay::start(&addr);
    relay.log.wait_for(&registered, 1).await;
    let machine = running.devices.relay_machine_id().unwrap();
    let server = running.devices.server_public_key().unwrap();
    let mut phone = connect_phone(&relay, &machine, &key, &server)
        .await
        .unwrap();
    assert!(phone.ask("ping").await.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setting_change_disconnects_and_connects_again() {
    let relay = Relay::start("127.0.0.1:0");
    let running = start("setting", &relay);
    pair(&running);
    let id = logged_id(&running);
    relay.log.wait_for(&format!("{id} registered"), 1).await;

    write_config(&running.home, None);
    relay.log.wait_for(&format!("{id} disconnected"), 1).await;

    write_config(&running.home, Some(&relay.url()));
    relay.log.wait_for(&format!("{id} registered"), 2).await;
    // One connection at a time: the new one never took over a live one.
    assert_eq!(relay.log.count("re-registered"), 0);
}

/// A device's pairing stream as a byte stream for `pair_as_device`: what it writes goes out as
/// one binary frame per flush, what the relay brings is read in order; the end of the stream
/// reads as the end of file.
struct PairingStream {
    ws: tokio_tungstenite::tungstenite::WebSocket<std::net::TcpStream>,
    out: Vec<u8>,
    inbox: Vec<u8>,
}

impl PairingStream {
    /// Connects to the relay with the session id `session` for `machine`; `None` when the relay
    /// refused.
    fn connect(addr: &str, machine: &str, session: &str) -> Option<Self> {
        use tokio_tungstenite::tungstenite;
        let tcp = std::net::TcpStream::connect(addr).unwrap();
        tcp.set_read_timeout(Some(LIMIT)).unwrap();
        let (mut ws, _) = tungstenite::client(format!("ws://{addr}{DEVICE_PATH}"), tcp).unwrap();
        let connect = json!({ "type": "connect", "machine": machine, "session": session });
        ws.send(Message::Text(connect.to_string().into())).unwrap();
        match ws.read().unwrap() {
            Message::Text(text) if text.contains("\"connected\"") => Some(Self {
                ws,
                out: Vec::new(),
                inbox: Vec::new(),
            }),
            _ => None,
        }
    }

    /// Whether the stream ended without another payload.
    fn closed(&mut self) -> bool {
        let mut byte = [0u8; 1];
        matches!(self.read(&mut byte), Ok(0))
    }
}

impl Read for PairingStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        while self.inbox.is_empty() {
            match self.ws.read() {
                Ok(Message::Binary(payload)) => self.inbox.extend_from_slice(&payload),
                Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_)) => {}
                Ok(Message::Text(_) | Message::Close(_)) | Err(_) => return Ok(0),
            }
        }
        let n = buf.len().min(self.inbox.len());
        buf[..n].copy_from_slice(&self.inbox[..n]);
        self.inbox.drain(..n);
        Ok(n)
    }
}

impl Write for PairingStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.out.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let frame = std::mem::take(&mut self.out);
        self.ws
            .send(Message::Binary(frame.into()))
            .map_err(std::io::Error::other)
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// The phone's side of a pairing through the relay on the stream `pair:<offer id>`: the check
/// code, and whether the server closed the stream after the handshake.
async fn pair_through(
    relay: &Relay,
    offer: &PairingOffer,
    key: &StaticKey,
) -> (Result<CheckCode, PairingError>, bool) {
    let (addr, offer, key) = (relay.addr.clone(), offer.clone(), key.clone());
    tokio::task::spawn_blocking(move || {
        let session = format!("pair:{}", offer.offer_id);
        let mut stream = PairingStream::connect(&addr, &offer.machine_id, &session)
            .expect("the relay connects a pairing stream");
        let code = pair_as_device(&mut stream, &offer, &key, "Pixel 9", now_ms());
        (code, stream.closed())
    })
    .await
    .unwrap()
}

fn start_offer(running: &Running, relay: &Relay) -> DevicePairOffer {
    let answer = running
        .client
        .request("device.pair.start", json!({ "relay_url": relay.url() }))
        .unwrap();
    serde_json::from_value(answer).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_pairs_through_the_relay_and_then_opens_a_session() {
    let relay = Relay::start("127.0.0.1:0");
    let running = start("pair-through", &relay);
    let mut events = running.client.subscribe().unwrap();
    let answer = start_offer(&running, &relay);
    // Nothing is paired: the open offer alone brings the server to the relay.
    relay
        .log
        .wait_for(&format!("{} registered", logged_id(&running)), 1)
        .await;
    let machine = running.devices.relay_machine_id().unwrap();
    assert_eq!(answer.machine_id, machine);
    let offer = PairingOffer::parse(&answer.uri).unwrap();
    assert_eq!(offer.machine_id, machine);

    let key = StaticKey::generate().unwrap();
    let (code, closed) = pair_through(&relay, &offer, &key).await;
    let code = code.unwrap();
    assert!(closed, "the pairing stream closes after the handshake");
    let requested = tokio::task::spawn_blocking(move || {
        events
            .find_map(|e| match e.unwrap() {
                Event::DevicePairRequested {
                    offer_id,
                    name,
                    check_code,
                } => Some((offer_id, name, check_code)),
                _ => None,
            })
            .unwrap()
    })
    .await
    .unwrap();
    assert_eq!(
        requested,
        (
            offer.offer_id.clone(),
            "Pixel 9".to_string(),
            code.to_string()
        )
    );
    // Not paired before the user confirms: its session is refused.
    assert!(
        connect_phone(&relay, &machine, &key, &offer.server_key)
            .await
            .is_err()
    );

    let confirmed = running
        .client
        .request(
            "device.pair.confirm",
            json!({ "offer_id": offer.offer_id, "accept": true }),
        )
        .unwrap();
    assert_eq!(confirmed["device"]["name"], "Pixel 9");
    let mut phone = connect_phone(&relay, &machine, &key, &offer.server_key)
        .await
        .unwrap();
    let ping = phone.ask("ping").await.unwrap();
    assert_eq!(
        ping["result"]["protocol"],
        json!(poimen_protocol::PROTOCOL_VERSION)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pairing_stream_of_no_open_offer_is_closed_and_pairs_nothing() {
    let relay = Relay::start("127.0.0.1:0");
    let running = start("pair-unknown", &relay);
    let answer = start_offer(&running, &relay);
    relay
        .log
        .wait_for(&format!("{} registered", logged_id(&running)), 1)
        .await;
    let offer = PairingOffer::parse(&answer.uri).unwrap();
    let key = StaticKey::generate().unwrap();

    // An offer the server never issued, with the secret of the real one.
    let unknown = PairingOffer {
        offer_id: "pair-0000000000000000".into(),
        ..offer.clone()
    };
    let (code, closed) = pair_through(&relay, &unknown, &key).await;
    assert!(code.is_err(), "{code:?}");
    assert!(closed);

    // The real offer serves one handshake; a second stream for it finds it used.
    let (first, _) = pair_through(&relay, &offer, &key).await;
    assert!(first.is_ok(), "{first:?}");
    let (again, closed) = pair_through(&relay, &offer, &StaticKey::generate().unwrap()).await;
    assert!(again.is_err(), "{again:?}");
    assert!(closed);
    let listed = running.client.request("device.list", json!({})).unwrap();
    assert_eq!(listed["devices"], json!([]));
}
