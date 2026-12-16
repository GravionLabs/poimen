//! Paired devices of ADR 0037 over a real server: `device.*` is local-only, a revoke ends the
//! device's connections, and the server's private key reaches no answer and no log.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use poimen_client::transport::{Conn, Listener};
use poimen_client::{Client, ClientError};
use poimen_link::StaticKey;
use poimen_protocol::{DeviceListResult, ErrorCode};
use poimen_server::{Config, DeviceLink, PtyHost, Server};
use serde_json::{Value, json};

struct Running {
    client: Client,
    devices: DeviceLink,
    state_file: PathBuf,
    dir: ServerDir,
}

fn start(name: &str) -> Running {
    let dir = ServerDir::new(&format!("poimen-devices-{name}-"));
    let state_file = dir.join("state").join("server.json");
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
        state_file,
        dir,
    }
}

/// A connection pair: the server's end goes to [`DeviceLink::serve`], the test keeps the other,
/// as a fake device session would.
fn device_connection(running: &Running, device_id: &str) -> Conn {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let socket = running.dir.join(format!("device-{n}.sock"));
    let listener = Listener::bind(&socket).unwrap();
    let device_end = Conn::connect(&socket).unwrap();
    let server_end = listener.accept().unwrap();
    running
        .devices
        .serve(device_id, server_end)
        .unwrap_or_else(|(_, m)| panic!("{m}"));
    device_end
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    device_end
}

/// Sends one request on the device's connection and reads the answer line; `None` when the
/// server closed the connection.
fn ask(conn: &Conn, method: &str, params: Value) -> Option<Value> {
    let line = json!({ "id": "1", "method": method, "params": params }).to_string() + "\n";
    if (&*conn).write_all(line.as_bytes()).is_err() {
        return None;
    }
    let mut answer = String::new();
    match BufReader::new(conn).read_line(&mut answer) {
        Ok(n) if n > 0 => Some(serde_json::from_str(&answer).unwrap()),
        _ => None,
    }
}

/// The next line the server sends on the device's connection.
fn next_line(conn: &Conn) -> Value {
    let mut line = String::new();
    let read = BufReader::new(conn).read_line(&mut line).unwrap();
    assert!(read > 0, "the connection ended");
    serde_json::from_str(&line).unwrap()
}

fn error_code(answer: &Value) -> &str {
    answer["error"]["code"].as_str().unwrap_or("none")
}

fn list(client: &Client) -> DeviceListResult {
    serde_json::from_value(client.request("device.list", json!({})).unwrap()).unwrap()
}

#[test]
fn device_requests_are_local_only() {
    let running = start("local-only");
    let phone = running
        .devices
        .pair("phone", StaticKey::generate().unwrap().public())
        .unwrap();
    let conn = device_connection(&running, &phone.id);

    let listed = list(&running.client);
    assert_eq!(listed.devices.len(), 1);
    assert_eq!(listed.devices[0].id, phone.id);
    assert_eq!(listed.devices[0].public_key, phone.public_key);
    // Serving the connection noted when the device was seen.
    assert!(listed.devices[0].last_seen.is_some());
    assert_eq!(
        listed.server_public_key,
        running.devices.server_public_key().unwrap().to_base64()
    );

    for (method, params) in [
        ("device.list", json!({})),
        ("device.revoke", json!({ "id": phone.id })),
        (
            "device.set",
            json!({ "id": phone.id, "allow_approvals": true }),
        ),
        ("device.pair.start", json!({ "relay_url": "wss://relay" })),
        (
            "device.pair.confirm",
            json!({ "offer_id": "pair-1", "accept": true }),
        ),
    ] {
        let answer = ask(&conn, method, params).expect("an answer");
        assert_eq!(error_code(&answer), "not_allowed", "{method}: {answer}");
    }
    // The refused revoke and set changed nothing.
    let listed = list(&running.client);
    assert_eq!(listed.devices.len(), 1);
    assert!(!listed.devices[0].allow_approvals);
    // Other requests still reach the server on that connection.
    let ping = ask(&conn, "ping", json!({})).expect("an answer");
    assert!(ping["result"]["protocol"].is_u64(), "{ping}");
}

#[test]
fn a_revoke_closes_the_device_connection_and_refuses_the_device() {
    let running = start("revoke");
    let phone = running
        .devices
        .pair("phone", StaticKey::generate().unwrap().public())
        .unwrap();
    let tablet = running
        .devices
        .pair("tablet", StaticKey::generate().unwrap().public())
        .unwrap();
    let phone_conn = device_connection(&running, &phone.id);
    let tablet_conn = device_connection(&running, &tablet.id);
    assert!(ask(&phone_conn, "ping", json!({})).is_some());

    let revoked = running
        .client
        .request("device.revoke", json!({ "id": phone.id }))
        .unwrap();
    assert_eq!(revoked, json!({ "revoked": true, "closed": 1 }));

    // Closed at once: the device reads the end of the connection, without asking first.
    #[cfg(unix)]
    {
        let mut rest = String::new();
        let read = BufReader::new(&phone_conn).read_line(&mut rest).unwrap();
        assert_eq!(read, 0, "{rest}");
    }
    let after = ask(&phone_conn, "ping", json!({}));
    assert!(
        after.is_none() || error_code(after.as_ref().unwrap()) == "not_allowed",
        "{after:?}"
    );
    // A new connection of the revoked device is refused; the other device keeps its own.
    let listener = Listener::bind(&running.dir.join("again.sock")).unwrap();
    let _device_end = Conn::connect(&running.dir.join("again.sock")).unwrap();
    let refused = running
        .devices
        .serve(&phone.id, listener.accept().unwrap())
        .unwrap_err();
    assert_eq!(refused.0, ErrorCode::NotAllowed);
    assert!(ask(&tablet_conn, "ping", json!({})).is_some());
    let left: Vec<String> = list(&running.client)
        .devices
        .into_iter()
        .map(|d| d.id)
        .collect();
    assert_eq!(left, vec![tablet.id]);

    match running
        .client
        .request("device.revoke", json!({ "id": phone.id }))
    {
        Err(ClientError::Server { code, .. }) => assert_eq!(code, ErrorCode::NotFound),
        other => panic!("{other:?}"),
    }
}

#[test]
fn device_set_changes_the_approval_setting() {
    let running = start("set");
    let phone = running
        .devices
        .pair("phone", StaticKey::generate().unwrap().public())
        .unwrap();
    assert!(!phone.allow_approvals);

    let answer = running
        .client
        .request(
            "device.set",
            json!({ "id": phone.id, "allow_approvals": true }),
        )
        .unwrap();
    assert_eq!(answer["device"]["allow_approvals"], json!(true));
    assert!(list(&running.client).devices[0].allow_approvals);
}

#[test]
fn the_private_key_is_in_no_answer_and_no_log() {
    let running = start("secret");
    let phone = running
        .devices
        .pair("phone", StaticKey::generate().unwrap().public())
        .unwrap();
    let answer = running.client.request("device.list", json!({})).unwrap();
    running
        .client
        .request("device.revoke", json!({ "id": phone.id }))
        .unwrap();

    let key_file = running.state_file.with_file_name("server-key");
    let key: Value = serde_json::from_str(&std::fs::read_to_string(&key_file).unwrap()).unwrap();
    let private = key["private_key"].as_str().unwrap();
    assert_eq!(private.len(), 44, "32 bytes of base64");
    assert!(!answer.to_string().contains(private));
    let log = std::fs::read_to_string(running.state_file.with_file_name("server.log")).unwrap();
    assert!(log.contains("revoked"), "{log}");
    assert!(!log.contains(private));
}

#[test]
fn a_revoke_ends_the_event_subscription_of_the_device_on_every_transport() {
    let running = start("subscribed");
    let phone = running
        .devices
        .pair("phone", StaticKey::generate().unwrap().public())
        .unwrap();
    let conn = device_connection(&running, &phone.id);
    let subscribed = ask(&conn, "events.subscribe", json!({})).expect("an answer");
    assert_eq!(
        subscribed["result"],
        json!({ "subscribed": true }),
        "{subscribed}"
    );
    let work = running.dir.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let cwd = work.display().to_string();
    running.client.create_space("before", &cwd).unwrap();
    assert_eq!(next_line(&conn)["event"], json!("space.created"));

    running
        .client
        .request("device.revoke", json!({ "id": phone.id }))
        .unwrap();
    running.client.create_space("after", &cwd).unwrap();

    // The revoke ended the subscription before it answered, so the space created after it never
    // reaches the device: the connection ends (a shutdown, Unix), or its last line says why
    // (named pipes, which have no shutdown).
    let mut line = String::new();
    if BufReader::new(&conn).read_line(&mut line).unwrap() > 0 {
        let last: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(error_code(&last), "not_allowed", "{last}");
        assert_eq!(last["id"], Value::Null, "{last}");
    }
}
