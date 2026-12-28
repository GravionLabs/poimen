//! The phone app's core against a real `poimen-server` and an in-process relay: it pairs with a
//! pasted offer on the `pair:<offer id>` stream, waits for the confirmation on the machine, then
//! keeps a Noise `IK` session, gets the answer of `ping`, the lists and the changes of the machine. A refused pairing adds nothing.

#[path = "../../../src-tauri/test-support/server_dir.rs"]
mod server_dir;
#[path = "../../../src-tauri/test-support/shipped_features.rs"]
mod shipped_features;
#[path = "../../../src-tauri/test-support/test_env.rs"]
mod test_env;
use server_dir::ServerDir;

use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use poimen_client::{Client, EventStream};
use poimen_link::PairingOffer;
use poimen_mobile_lib::alerts::Alert;
use poimen_mobile_lib::app::{App, MachineData, MachineView, PairOutcome, now_ms};
use poimen_mobile_lib::keystore::{DeviceKeyStore, MemoryKeyStore};
use poimen_mobile_lib::link::{Status, Timing};
use poimen_mobile_lib::machine_conn::{CallError, Data};
use poimen_mobile_lib::machines::PairedMachine;
use poimen_mobile_lib::pairing::{await_confirmation, pair};
use poimen_protocol::{DevicePairOffer, Event};
use poimen_relay::{Config as RelayConfig, Log};
use poimen_server::{Config, DeviceLink, Server};
use serde_json::json;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::timeout;

const TOKEN: &str = "relay-token-of-the-test";
/// The safety net of every wait: the server reads the relay setting every 2 s.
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

    async fn wait_for(&self, needle: &str) {
        let mut changed = self.changed.subscribe();
        let found = |_: &usize| self.text.lock().unwrap().contains(needle);
        let waited = timeout(LIMIT, changed.wait_for(found)).await;
        assert!(
            waited.is_ok(),
            "the relay did not log {needle:?}:\n{}",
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

/// A relay on a thread and runtime of its own, stopped on drop.
struct Relay {
    addr: String,
    log: Captured,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Relay {
    fn start() -> Self {
        let log = Captured::new();
        let (stop, stopped) = oneshot::channel::<()>();
        let (bound, bound_rx) = std::sync::mpsc::channel();
        let relay_log = log.clone();
        let thread = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async move {
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                bound
                    .send(listener.local_addr().unwrap().to_string())
                    .unwrap();
                let serve =
                    poimen_relay::serve(listener, RelayConfig::new(TOKEN), Log::to(relay_log));
                tokio::select! {
                    _ = serve => {}
                    _ = stopped => {}
                }
            });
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
    dir: ServerDir,
}

/// A server whose user config points at `relay`, with the token file of mode 0600.
fn start_server(name: &str, relay: &Relay) -> Running {
    let dir = ServerDir::new(&format!("poimen-mobile-{name}-"));
    let home = dir.join("home");
    let token_file = home.join("relay-token");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(&token_file, TOKEN).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&token_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let path = poimen_core::settings::config_path(&home);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let config_text = json!({ "relay": { "url": relay.url(), "tokenFile": "~/relay-token" } });
    std::fs::write(&path, config_text.to_string()).unwrap();
    let state_file = dir.join("state").join("server.json");
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: state_file.clone(),
        history_dir: state_file.with_file_name("history"),
        scrollback: 1000,
        home: Some(home),
        pty_host: server_dir::pty_host(&dir),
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

/// An offer of the machine, as its QR code shows it; returns once the server is at the relay.
async fn offer(running: &Running, relay: &Relay) -> DevicePairOffer {
    let answer = running
        .client
        .request("device.pair.start", json!({ "relay_url": relay.url() }))
        .unwrap();
    let offer: DevicePairOffer = serde_json::from_value(answer).unwrap();
    let id = running.devices.relay_machine_id().unwrap();
    relay
        .log
        .wait_for(&format!("machine {} registered", &id[..12]))
        .await;
    offer
}

/// Waits until the machine shows the pairing request of `offer_id` (the device's third message
/// arrived), as the user sees it; its check code.
async fn requested(events: EventStream, offer_id: &str) -> String {
    let offer_id = offer_id.to_string();
    let found = tokio::task::spawn_blocking(move || {
        let mut events = events;
        events.find_map(|e| match e.unwrap() {
            Event::DevicePairRequested {
                offer_id: id,
                check_code,
                ..
            } if id == offer_id => Some(check_code),
            _ => None,
        })
    });
    timeout(LIMIT, found)
        .await
        .expect("the machine shows the request in time")
        .unwrap()
        .expect("the subscription ended")
}

fn confirm(running: &Running, offer_id: &str, accept: bool) {
    running
        .client
        .request(
            "device.pair.confirm",
            json!({ "offer_id": offer_id, "accept": accept }),
        )
        .unwrap();
}

/// Waits until the app lists one machine whose status satisfies `done`.
async fn wait_for_machine(
    changes: &mut watch::Receiver<usize>,
    app: &App,
    done: impl Fn(&MachineView) -> bool,
) -> MachineView {
    let waited = timeout(LIMIT, async {
        loop {
            if let Some(machine) = app.machines().into_iter().find(|m| done(m)) {
                return machine;
            }
            changes.changed().await.unwrap();
        }
    })
    .await;
    waited.unwrap_or_else(|_| panic!("no machine reached the state: {:?}", app.machines()))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_app_pairs_through_the_relay_then_reads_the_machine_and_its_changes() {
    let relay = Relay::start();
    let running = start_server("pair", &relay);
    let events = running.client.subscribe().unwrap();
    let offer = offer(&running, &relay).await;
    let book = running.dir.join("phone").join("machines.json");
    let (changed, mut changes) = watch::channel(0usize);
    let (data_tx, mut data) = mpsc::unbounded_channel();
    let app = App::new(
        &book,
        Arc::new(MemoryKeyStore::default()),
        Timing::default(),
        move || changed.send_modify(|n| *n += 1),
        move |d| {
            let _ = data_tx.send(d);
        },
    );

    let started = app.pair_start(&offer.uri, "Pixel 9").await.unwrap();
    assert_eq!(started.offer_id, offer.offer_id);
    assert_eq!(started.machine_id, offer.machine_id);
    assert_eq!(started.check_code.len(), 6);
    assert!(app.machines().is_empty(), "not paired before the confirm");

    // The machine shows the same code; the user confirms there.
    assert_eq!(requested(events, &offer.offer_id).await, started.check_code);
    let listed = running.client.request("device.list", json!({})).unwrap();
    assert_eq!(listed["devices"], json!([]));
    confirm(&running, &offer.offer_id, true);
    assert_eq!(
        app.pair_wait(&offer.offer_id).await.unwrap(),
        PairOutcome::Confirmed
    );

    let connected = wait_for_machine(&mut changes, &app, |m| {
        matches!(m.status, Status::Connected { .. })
    })
    .await;
    assert_eq!(
        connected.status,
        Status::Connected {
            version: env!("CARGO_PKG_VERSION").into()
        }
    );
    assert_eq!(connected.machine_id, offer.machine_id);
    assert_eq!(connected.connection, 1, "the first connection of this run");
    assert_eq!(connected.relay_url, relay.url());
    assert!(connected.last_seen.is_some());
    let listed = running.client.request("device.list", json!({})).unwrap();
    assert_eq!(listed["devices"][0]["name"], "Pixel 9");

    // The book keeps the machine for the next start, without a secret.
    let saved = std::fs::read_to_string(&book).unwrap();
    assert!(saved.contains(&offer.machine_id), "{saved}");
    assert!(saved.contains(&offer.server_public_key), "{saved}");
    assert!(!saved.contains("secret"), "{saved}");

    // The lists of a new connection, then the changes, without a request of the test.
    let spaces = next_answer(&mut data, "space.list", |_| true).await;
    assert_eq!(spaces.machine_id, offer.machine_id);
    // The shape the views read (`MachineData` of `bridge.ts`).
    let sent = serde_json::to_value(&spaces).unwrap();
    assert_eq!(sent["machineId"], offer.machine_id.as_str());
    assert_eq!(sent["kind"], "answer");
    assert_eq!(sent["method"], "space.list");
    assert!(sent["result"]["spaces"].is_array(), "{sent}");
    next_answer(&mut data, "terminal.list", |_| true).await;
    let space = running
        .client
        .request(
            "space.create",
            json!({ "name": "api", "cwd": running.dir.join("home"), "layout": false }),
        )
        .unwrap();
    let space_id = space["space"]["id"].as_str().unwrap().to_string();
    next_answer(&mut data, "space.list", |r| {
        r["spaces"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == space_id.as_str())
    })
    .await;
    let terminal = running
        .client
        .request("terminal.create", json!({ "space_id": space_id }))
        .unwrap();
    let terminal_id = terminal["terminal"]["id"].as_str().unwrap().to_string();
    next_answer(&mut data, "terminal.list", |r| {
        r["terminals"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == terminal_id.as_str())
    })
    .await;
    running
        .client
        .request(
            "terminal.report_agent",
            json!({
                "terminal_id": terminal_id,
                "seq": 1,
                "status": "blocked",
                "agent": "claude",
                "message": "May I run the tests?"
            }),
        )
        .unwrap();
    let status = timeout(LIMIT, async {
        loop {
            let d = data.recv().await.unwrap();
            if let Data::Event { event, data } = d.data
                && event == "agent.status_changed"
            {
                return data;
            }
        }
    })
    .await
    .expect("the status change arrives");
    assert_eq!(status["terminal_id"], terminal_id.as_str());
    assert_eq!(status["status"], "blocked");
    assert_eq!(status["message"], "May I run the tests?");

    // A view that starts listening now gets the same state from the replay.
    let replayed: Vec<_> = app.machine_data().into_iter().map(|d| d.data).collect();
    assert!(matches!(&replayed[0], Data::Answer { method, .. } if method == "space.list"));
    assert!(replayed.iter().any(|d| matches!(d,
        Data::Event { data, .. } if data["status"] == "blocked" && data["terminal_id"] == terminal_id.as_str())
        || matches!(d, Data::Answer { result, .. }
            if result["terminals"][0]["agent"]["status"] == "blocked")));

    calls_reach_the_machine(&app, &running, &mut data, &offer.machine_id, &terminal_id).await;

    // A new loop dials again: the next connection gets the next number, so the views forget
    // what they learned on the first one (a refused approval).
    app.start().await;
    let again = wait_for_machine(&mut changes, &app, |m| m.connection >= 2).await;
    assert_eq!(again.connection, 2, "the second connection of this run");
    assert!(matches!(again.status, Status::Connected { .. }));
}

/// The views' calls through the relay: the server's results and refusals reach the phone as they
/// are, and a stale answer makes the core ask the terminal list again.
async fn calls_reach_the_machine(
    app: &App,
    running: &Running,
    data: &mut mpsc::UnboundedReceiver<MachineData>,
    machine_id: &str,
    terminal_id: &str,
) {
    assert_eq!(
        app.agent_prompt(machine_id, terminal_id, "go on").await,
        Ok(json!({ "sent": false, "refused": "blocked" }))
    );
    assert_eq!(
        app.agent_prompt(machine_id, terminal_id, "/clear").await,
        Err(CallError::new(
            "invalid_params",
            "the prompt must not start with `!` or `/`"
        ))
    );
    assert_eq!(
        app.agent_prompt("unknown", terminal_id, "go on").await,
        Err(CallError::new("not_found", "no such machine is paired"))
    );

    while data.try_recv().is_ok() {}
    assert_eq!(
        app.agent_answer(machine_id, terminal_id, "q-gone", "Red")
            .await,
        Ok(json!({ "answered": false, "refused": "stale" }))
    );
    next_answer(data, "terminal.list", |_| true).await;

    // A permission request after a turn, as the hook reports it.
    running
        .client
        .request(
            "terminal.report_agent",
            json!({ "terminal_id": terminal_id, "seq": 2, "status": "working", "agent": "claude" }),
        )
        .unwrap();
    running
        .client
        .request(
            "terminal.report_agent",
            json!({
                "terminal_id": terminal_id,
                "seq": 3,
                "status": "blocked",
                "agent": "claude",
                "message": "Bash: ls",
                "question": {
                    "kind": "permission",
                    "text": "Bash: ls",
                    "choices": ["allow once", "deny"]
                }
            }),
        )
        .unwrap();
    // The status event carries no question: the core asks the terminal list for it.
    let listed = next_answer(data, "terminal.list", |r| {
        r["terminals"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["agent"]["question"]["kind"] == "permission")
    })
    .await;
    let Data::Answer { result, .. } = listed.data else {
        unreachable!()
    };
    let question = result["terminals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == terminal_id)
        .unwrap()["agent"]["question"]
        .clone();
    let id = question["id"].as_str().unwrap();
    // A device's `allow_approvals` is off by default: the phone learns it from the refusal.
    assert_eq!(
        app.agent_answer(machine_id, terminal_id, id, "allow once")
            .await,
        Err(CallError::new(
            "not_allowed",
            "this device may not answer permission requests (allow_approvals is off)"
        ))
    );
}

/// Waits for an answer of `method` whose result satisfies `done`.
async fn next_answer(
    data: &mut mpsc::UnboundedReceiver<MachineData>,
    method: &str,
    done: impl Fn(&serde_json::Value) -> bool,
) -> MachineData {
    let waited = timeout(LIMIT, async {
        loop {
            let d = data.recv().await.expect("the app keeps sending");
            if let Data::Answer { method: m, result } = &d.data
                && m == method
                && done(result)
            {
                return d;
            }
        }
    })
    .await;
    waited.unwrap_or_else(|_| panic!("no answer of {method} arrived"))
}

/// A paired phone that is connected, with what it sent the views and the notifications it showed.
struct Phone {
    app: Arc<App>,
    changes: watch::Receiver<usize>,
    data: mpsc::UnboundedReceiver<MachineData>,
    alerts: mpsc::UnboundedReceiver<Alert>,
}

/// Pairs a phone named `name` with the machine and waits until it is connected and listed the
/// terminals.
async fn paired_phone(running: &Running, relay: &Relay, name: &str) -> Phone {
    let events = running.client.subscribe().unwrap();
    let offer = offer(running, relay).await;
    let (changed, mut changes) = watch::channel(0usize);
    let (data_tx, mut data) = mpsc::unbounded_channel();
    let (alert_tx, alerts) = mpsc::unbounded_channel();
    let app = App::new(
        &running.dir.join(name).join("machines.json"),
        Arc::new(MemoryKeyStore::default()),
        Timing::default(),
        move || changed.send_modify(|n| *n += 1),
        move |d| {
            let _ = data_tx.send(d);
        },
    );
    app.on_alert(move |a| {
        let _ = alert_tx.send(a);
    });
    let started = app.pair_start(&offer.uri, name).await.unwrap();
    requested(events, &offer.offer_id).await;
    confirm(running, &offer.offer_id, true);
    assert_eq!(
        app.pair_wait(&offer.offer_id).await.unwrap(),
        PairOutcome::Confirmed
    );
    assert_eq!(started.machine_id, offer.machine_id);
    wait_for_machine(&mut changes, &app, |m| {
        matches!(m.status, Status::Connected { .. })
    })
    .await;
    next_answer(&mut data, "terminal.list", |_| true).await;
    Phone {
        app,
        changes,
        data,
        alerts,
    }
}

fn report(running: &Running, terminal_id: &str, seq: u64, status: &str) {
    running
        .client
        .request(
            "terminal.report_agent",
            json!({ "terminal_id": terminal_id, "seq": seq, "status": status, "agent": "claude",
                    "message": "May I run the tests?" }),
        )
        .unwrap();
}

/// Waits until `phone` got the status `status` of `terminal_id`.
async fn status_arrived(phone: &mut Phone, terminal_id: &str, status: &str) {
    timeout(LIMIT, async {
        loop {
            let d = phone.data.recv().await.expect("the app keeps sending");
            if let Data::Event { event, data } = d.data
                && event == "agent.status_changed"
                && data["terminal_id"] == terminal_id
                && data["status"] == status
            {
                return;
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("the status {status} did not arrive"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_phone_notifies_a_waiting_or_done_agent_and_a_revoked_one_does_not() {
    let relay = Relay::start();
    let running = start_server("notify", &relay);
    let mut kept = paired_phone(&running, &relay, "kept").await;
    let mut revoked = paired_phone(&running, &relay, "revoked").await;
    let space = running
        .client
        .request(
            "space.create",
            json!({ "name": "api", "cwd": running.dir.join("home"), "layout": false }),
        )
        .unwrap();
    let space_id = space["space"]["id"].as_str().unwrap().to_string();
    let terminal = running
        .client
        .request("terminal.create", json!({ "space_id": space_id }))
        .unwrap();
    let terminal_id = terminal["terminal"]["id"].as_str().unwrap().to_string();
    for phone in [&mut kept, &mut revoked] {
        next_answer(&mut phone.data, "terminal.list", |r| {
            r["terminals"][0]["id"] == terminal_id.as_str()
        })
        .await;
    }

    // Shown, the app lists the status and notifies nothing.
    report(&running, &terminal_id, 1, "blocked");
    status_arrived(&mut kept, &terminal_id, "blocked").await;
    // Both phones: hidden before the status arrives, one would notify it.
    status_arrived(&mut revoked, &terminal_id, "blocked").await;
    assert!(
        kept.alerts.try_recv().is_err(),
        "no notification while shown"
    );

    // Hidden, it notifies.
    kept.app.set_foreground(false);
    revoked.app.set_foreground(false);
    report(&running, &terminal_id, 2, "working");
    status_arrived(&mut kept, &terminal_id, "working").await;
    report(&running, &terminal_id, 3, "done");
    let alert = timeout(LIMIT, kept.alerts.recv())
        .await
        .expect("the done agent is notified")
        .unwrap();
    assert_eq!(alert.title, "claude is done");
    assert!(alert.body.contains("api"), "{}", alert.body);
    assert!(!alert.body.contains("May I"), "{}", alert.body);
    let shown = timeout(LIMIT, revoked.alerts.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        shown, alert,
        "the other phone notifies the same before its revoke"
    );

    // A revoked device: the server ends its sessions and refuses its key.
    let listed = running.client.request("device.list", json!({})).unwrap();
    let id = listed["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["name"] == "revoked")
        .unwrap()["id"]
        .clone();
    running
        .client
        .request("device.revoke", json!({ "id": id }))
        .unwrap();
    wait_for_machine(&mut revoked.changes, &revoked.app, |m| {
        matches!(m.status, Status::Waiting { .. })
    })
    .await;
    report(&running, &terminal_id, 4, "working");
    report(&running, &terminal_id, 5, "blocked");
    let alert = timeout(LIMIT, kept.alerts.recv())
        .await
        .expect("the waiting agent is notified")
        .unwrap();
    assert_eq!(alert.title, "claude waits");
    // Both phones got the same events at once before: once the kept one has the next status, a
    // revoked one still connected would have had the blocked one.
    report(&running, &terminal_id, 6, "working");
    status_arrived(&mut kept, &terminal_id, "working").await;
    let extra = revoked.alerts.try_recv();
    assert!(
        extra.is_err(),
        "a revoked device notifies nothing: {extra:?}"
    );

    // The machine closes each new session without an answer: after three the phone says so.
    wait_for_machine(&mut revoked.changes, &revoked.app, |m| {
        m.status == Status::NotAccepted
    })
    .await;
    // Pairing again works as before, and the status goes with the accepted session.
    pair_again(&running, &relay, &mut revoked, "revoked").await;

    // A remove is local: the machine still lists the phone, which forgot the machine.
    let listed = running.client.request("device.list", json!({})).unwrap();
    let machine_id = kept.app.machines()[0].machine_id.clone();
    kept.app.remove(&machine_id).unwrap();
    assert!(kept.app.machines().is_empty());
    assert!(kept.app.machine_data().is_empty());
    let after = running.client.request("device.list", json!({})).unwrap();
    let ids = |list: &serde_json::Value| {
        list["devices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["id"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&after), ids(&listed));
    // Still listed there, so the machine accepts the kept device key at once and has nothing to
    // confirm.
    let events = running.client.subscribe().unwrap();
    let offer = offer(&running, &relay).await;
    kept.app.pair_start(&offer.uri, "kept").await.unwrap();
    requested(events, &offer.offer_id).await;
    let confirmed = running.client.request(
        "device.pair.confirm",
        json!({ "offer_id": offer.offer_id, "accept": true }),
    );
    assert!(confirmed.is_err(), "{confirmed:?}");
    assert_eq!(
        kept.app.pair_wait(&offer.offer_id).await.unwrap(),
        PairOutcome::Confirmed
    );
    wait_for_machine(&mut kept.changes, &kept.app, |m| {
        matches!(m.status, Status::Connected { .. })
    })
    .await;
    assert_eq!(
        kept.app.machines()[0].connection,
        1,
        "pairing a removed machine starts clean"
    );
}

/// Pairs a revoked `phone` with the machine once more and waits until it is connected.
async fn pair_again(running: &Running, relay: &Relay, phone: &mut Phone, name: &str) {
    let events = running.client.subscribe().unwrap();
    let offer = offer(running, relay).await;
    phone.app.pair_start(&offer.uri, name).await.unwrap();
    requested(events, &offer.offer_id).await;
    confirm(running, &offer.offer_id, true);
    assert_eq!(
        phone.app.pair_wait(&offer.offer_id).await.unwrap(),
        PairOutcome::Confirmed
    );
    wait_for_machine(&mut phone.changes, &phone.app, |m| {
        matches!(m.status, Status::Connected { .. })
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_pairing_keeps_no_machine_though_the_user_confirms_later() {
    let relay = Relay::start();
    let running = start_server("cancel", &relay);
    let events = running.client.subscribe().unwrap();
    let offer = offer(&running, &relay).await;
    let book = running.dir.join("phone").join("machines.json");
    let app = App::new(
        &book,
        Arc::new(MemoryKeyStore::default()),
        Timing::default(),
        || {},
        |_| {},
    );
    app.pair_start(&offer.uri, "Pixel 9").await.unwrap();
    requested(events, &offer.offer_id).await;
    let mut wait = Box::pin(app.pair_wait(&offer.offer_id));
    // Polled once, the wait runs; the machine accepts nothing before the confirm.
    assert!(timeout(Duration::ZERO, &mut wait).await.is_err());

    app.pair_cancel(&offer.uri);
    confirm(&running, &offer.offer_id, true);

    let ended = timeout(LIMIT, wait).await.unwrap();
    assert_eq!(ended.unwrap_err(), "the pairing was cancelled");
    assert!(app.machines().is_empty());
    assert!(!book.exists(), "nothing was saved");
    let again = app.pair_wait(&offer.offer_id).await;
    assert!(again.is_err(), "the pairing is gone: {again:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_pairing_gets_no_session() {
    let relay = Relay::start();
    let running = start_server("refuse", &relay);
    let events = running.client.subscribe().unwrap();
    let answer = offer(&running, &relay).await;
    let offer = PairingOffer::parse(&answer.uri).unwrap();
    let key = MemoryKeyStore::default().device_key().unwrap();

    let code = pair(&offer, &key, "Pixel 9", now_ms()).await.unwrap();
    assert_eq!(requested(events, &offer.offer_id).await, code.as_str());
    confirm(&running, &offer.offer_id, false);
    // One attempt at the end of the wait: the machine closes the session without an answer.
    let machine = PairedMachine::from_offer(&offer);
    let refused = await_confirmation(&machine, &key, 0, now_ms).await;
    assert!(refused.is_err());
    // The offer is used: a second handshake with it is refused too.
    assert!(pair(&offer, &key, "Pixel 9", now_ms()).await.is_err());
}

#[tokio::test]
async fn an_expired_offer_is_refused_before_any_connection() {
    // Nothing listens at this relay: an attempt to connect would fail with another error.
    let uri = "poimen-pair:v1?relay=ws%3A%2F%2F127.0.0.1%3A9&machine=66687aadf862bd776c8fc18b8e9f8e20089714856ee233b3902a591d0d5f2925&key=CQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQk&id=pair-1&secret=BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc&expires=1000";
    let offer = PairingOffer::parse(uri).unwrap();
    let key = MemoryKeyStore::default().device_key().unwrap();
    let failure = pair(&offer, &key, "Pixel 9", 1000).await.unwrap_err();
    assert!(failure.to_string().contains("expired"), "{failure}");
}

#[tokio::test]
async fn a_relay_url_that_is_not_a_websocket_is_refused() {
    let Err(error) = poimen_mobile_lib::relay::connect("https://relay.example", "m", "s").await
    else {
        panic!("connected to an https:// URL");
    };
    assert!(error.to_string().contains("ws://"), "{error}");
}
