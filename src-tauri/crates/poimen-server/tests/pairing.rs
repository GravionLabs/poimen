//! Pairing a device over a real server (ADR 0037 steps 1 to 3): the offer of
//! `device.pair.start`, the handshake through `DeviceLink::accept_pairing`, and
//! `device.pair.confirm`, which alone adds the device.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::path::PathBuf;
use std::thread;

use poimen_client::transport::{Conn, Listener};
use poimen_client::{Client, ClientError, EventStream};
use poimen_link::{
    CheckCode, PairingError, PairingOffer, PairingRequest, StaticKey, pair_as_device,
};
use poimen_protocol::{
    DeviceListResult, DevicePairConfirmResult, DevicePairOffer, ErrorCode, Event,
};
use poimen_server::{Config, DeviceLink, PtyHost, Server};
use serde_json::json;

struct Running {
    client: Client,
    devices: DeviceLink,
    dir: ServerDir,
}

fn start(name: &str) -> Running {
    let dir = ServerDir::new(&format!("poimen-pairing-{name}-"));
    let state_file: PathBuf = dir.join("state").join("server.json");
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: state_file.clone(),
        history_dir: state_file.with_file_name("history"),
        scrollback: 1000,
        home: None,
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    let server = Server::bind(config.clone()).unwrap();
    let devices = server.devices();
    dir.serve(server);
    Running {
        client: Client::new(&config.socket),
        devices,
        dir,
    }
}

fn offer(running: &Running) -> DevicePairOffer {
    let answer = running
        .client
        .request(
            "device.pair.start",
            json!({ "relay_url": "wss://relay.example" }),
        )
        .unwrap();
    serde_json::from_value(answer).unwrap()
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// Runs a device's handshake with `uri` against the server, over a socket pair as the relay
/// would give: the server's side on a thread, the device's here.
fn pair(
    running: &Running,
    uri: &str,
    device_key: &StaticKey,
    socket: &str,
) -> (
    Result<CheckCode, PairingError>,
    Result<PairingRequest, PairingError>,
) {
    let path = running.dir.join(socket);
    let listener = Listener::bind(&path).unwrap();
    let device_end = Conn::connect(&path).unwrap();
    let server_end = listener.accept().unwrap();
    let devices = running.devices.clone();
    let server = thread::spawn(move || {
        let result = devices.accept_pairing(&mut &server_end);
        let _ = server_end.shutdown();
        result
    });
    let offer = PairingOffer::parse(uri).unwrap();
    let device = pair_as_device(&mut &device_end, &offer, device_key, "Pixel 9", now());
    let _ = device_end.shutdown();
    (device, server.join().unwrap())
}

fn list(client: &Client) -> DeviceListResult {
    serde_json::from_value(client.request("device.list", json!({})).unwrap()).unwrap()
}

fn confirm(client: &Client, offer_id: &str, accept: bool) -> DevicePairConfirmResult {
    let answer = client
        .request(
            "device.pair.confirm",
            json!({ "offer_id": offer_id, "accept": accept }),
        )
        .unwrap();
    serde_json::from_value(answer).unwrap()
}

/// The next pairing event of the subscription.
fn next_pairing_event(events: &mut EventStream) -> Event {
    events
        .find_map(|e| match e.unwrap() {
            e @ (Event::DevicePairRequested { .. } | Event::DevicePairResolved { .. }) => Some(e),
            _ => None,
        })
        .expect("the subscription ended")
}

#[test]
fn the_offer_names_the_relay_the_server_key_and_five_minutes() {
    let running = start("offer");
    let before = now();
    let answer = offer(&running);
    let parsed = PairingOffer::parse(&answer.uri).unwrap();
    assert_eq!(parsed.offer_id, answer.offer_id);
    assert_eq!(parsed.relay_url, "wss://relay.example");
    assert_eq!(answer.relay_url, "wss://relay.example");
    assert_eq!(
        answer.machine_id,
        running.devices.relay_machine_id().unwrap()
    );
    assert_eq!(parsed.machine_id, answer.machine_id);
    assert_eq!(parsed.expires_at, answer.expires_at);
    assert_eq!(
        parsed.server_key.to_base64(),
        list(&running.client).server_public_key
    );
    assert_eq!(answer.server_public_key, parsed.server_key.to_base64());
    let ttl = answer.expires_at - before;
    assert!((300_000..300_000 + 60_000).contains(&ttl), "{ttl}");
}

#[test]
fn a_device_is_added_only_after_confirm_with_accept() {
    let running = start("accept");
    let mut events = running.client.subscribe().unwrap();
    let offer = offer(&running);
    let device_key = StaticKey::generate().unwrap();

    let (device, server) = pair(&running, &offer.uri, &device_key, "accept.sock");
    let code = device.unwrap();
    assert_eq!(server.unwrap().check_code, code);
    assert_eq!(
        next_pairing_event(&mut events),
        Event::DevicePairRequested {
            offer_id: offer.offer_id.clone(),
            name: "Pixel 9".into(),
            check_code: code.to_string(),
        }
    );
    // Pending: not paired, so not listed and no session can be opened for it.
    assert!(list(&running.client).devices.is_empty());

    let added = confirm(&running.client, &offer.offer_id, true)
        .device
        .expect("the device is added");
    assert_eq!(added.name, "Pixel 9");
    assert_eq!(added.public_key, device_key.public().to_base64());
    assert!(!added.allow_approvals);
    assert_eq!(list(&running.client).devices, vec![added.clone()]);
    assert_eq!(
        next_pairing_event(&mut events),
        Event::DevicePairResolved {
            offer_id: offer.offer_id.clone(),
            device_id: Some(added.id),
        }
    );
    // A pairing is confirmed once.
    match running.client.request(
        "device.pair.confirm",
        json!({ "offer_id": offer.offer_id, "accept": true }),
    ) {
        Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::NotFound),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_dropped_pairing_adds_no_device() {
    let running = start("drop");
    let offer = offer(&running);
    let (device, server) = pair(
        &running,
        &offer.uri,
        &StaticKey::generate().unwrap(),
        "drop.sock",
    );
    device.unwrap();
    server.unwrap();
    assert_eq!(
        confirm(&running.client, &offer.offer_id, false).device,
        None
    );
    assert!(list(&running.client).devices.is_empty());
}

#[test]
fn an_offer_can_be_used_once() {
    let running = start("once");
    let offer = offer(&running);
    let key = StaticKey::generate().unwrap();
    let (first, _) = pair(&running, &offer.uri, &key, "first.sock");
    first.unwrap();
    let (second, server) = pair(&running, &offer.uri, &key, "second.sock");
    assert!(second.is_err(), "{second:?}");
    assert!(
        matches!(server, Err(PairingError::UnknownOffer)),
        "{server:?}"
    );
}

#[test]
fn a_malformed_relay_url_is_refused() {
    let running = start("relay-url");
    for relay_url in ["", "wss://a b", "wss://a\nb"] {
        match running
            .client
            .request("device.pair.start", json!({ "relay_url": relay_url }))
        {
            Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::InvalidParams),
            other => panic!("{relay_url:?}: {other:?}"),
        }
    }
}

#[test]
fn a_failed_confirm_resolves_the_pairing() {
    let running = start("conflict");
    let key = StaticKey::generate().unwrap();
    let first = offer(&running);
    pair(&running, &first.uri, &key, "first.sock").1.unwrap();
    confirm(&running.client, &first.offer_id, true)
        .device
        .expect("the device is added");

    let mut events = running.client.subscribe().unwrap();
    let second = offer(&running);
    pair(&running, &second.uri, &key, "second.sock").1.unwrap();
    assert!(matches!(
        next_pairing_event(&mut events),
        Event::DevicePairRequested { .. }
    ));
    match running.client.request(
        "device.pair.confirm",
        json!({ "offer_id": second.offer_id, "accept": true }),
    ) {
        Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::Conflict),
        other => panic!("{other:?}"),
    }
    // A later pairing, so that a missing event fails the test instead of blocking it.
    let third = offer(&running);
    let other = StaticKey::generate().unwrap();
    pair(&running, &third.uri, &other, "third.sock").1.unwrap();
    // The request is gone: the clients that show it drop it, and a second answer finds nothing.
    assert_eq!(
        next_pairing_event(&mut events),
        Event::DevicePairResolved {
            offer_id: second.offer_id.clone(),
            device_id: None,
        }
    );
    match running.client.request(
        "device.pair.confirm",
        json!({ "offer_id": second.offer_id, "accept": false }),
    ) {
        Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::NotFound),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_reject_before_the_handshake_withdraws_the_offer() {
    let running = start("withdraw");
    let mut events = running.client.subscribe().unwrap();
    let offer = offer(&running);
    assert_eq!(
        confirm(&running.client, &offer.offer_id, false).device,
        None
    );
    assert_eq!(
        next_pairing_event(&mut events),
        Event::DevicePairResolved {
            offer_id: offer.offer_id.clone(),
            device_id: None,
        }
    );
    let (device, server) = pair(
        &running,
        &offer.uri,
        &StaticKey::generate().unwrap(),
        "withdrawn.sock",
    );
    assert!(device.is_err(), "{device:?}");
    assert!(
        matches!(server, Err(PairingError::UnknownOffer)),
        "{server:?}"
    );
    assert!(list(&running.client).devices.is_empty());
}
