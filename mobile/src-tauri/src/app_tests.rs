//! The app over a key store that is lost, busy or slow, a removed machine and a cancelled pairing;
//! no machine answers.

use std::collections::VecDeque;
use std::sync::{OnceLock, Weak};
use std::thread::ThreadId;
use std::time::Duration;

use crate::keystore::{KeySlot, PlatformKeyStore, Stored};

use super::*;

/// A platform slot that gives the scripted answers to `load`, then `Missing`.
#[derive(Default)]
struct ScriptedSlot {
    answers: Mutex<VecDeque<Result<Stored, String>>>,
    loads: Arc<Mutex<usize>>,
    writes: Arc<Mutex<usize>>,
}

impl KeySlot for ScriptedSlot {
    fn load(&self) -> Result<Stored, String> {
        *lock(&self.loads) += 1;
        lock(&self.answers)
            .pop_front()
            .unwrap_or(Ok(Stored::Missing))
    }

    fn store(&self, _key: &str) -> Result<(), String> {
        *lock(&self.writes) += 1;
        Ok(())
    }
}

fn timing() -> Timing {
    Timing {
        first_retry: Duration::from_secs(1),
        max_retry: Duration::from_secs(8),
        ..Timing::default()
    }
}

/// An app with one paired machine whose statuses are recorded at every change.
fn app_with_machine(
    dir: &Path,
    keys: Arc<dyn DeviceKeyStore>,
) -> (Arc<App>, Arc<Mutex<Vec<Status>>>) {
    let book = dir.join("machines.json");
    let machine = PairedMachine {
        machine_id: "m1".into(),
        name: "Studio".into(),
        relay_url: "wss://relay.invalid".into(),
        server_key: StaticKey::generate().unwrap().public(),
        last_seen: None,
    };
    MachineBook::load(&book).add(machine).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let app_cell: Arc<OnceLock<Weak<App>>> = Arc::default();
    let (cell, record) = (app_cell.clone(), seen.clone());
    let app = App::new(
        &book,
        keys,
        timing(),
        move || {
            if let Some(app) = cell.get().and_then(Weak::upgrade) {
                lock(&record).extend(app.machines().into_iter().map(|m| m.status));
            }
        },
        |_| {},
    );
    let _ = app_cell.set(Arc::downgrade(&app));
    (app, seen)
}

#[tokio::test]
async fn a_lost_key_asks_to_pair_again_and_makes_no_new_key() {
    // Unreadable: the Keystore key is gone. Missing: the book came back from a backup alone.
    for stored in [Stored::Unreadable, Stored::Missing] {
        let dir = tempfile::tempdir().unwrap();
        let slot = ScriptedSlot::default();
        lock(&slot.answers).push_back(Ok(stored));
        let writes = slot.writes.clone();
        let (app, seen) = app_with_machine(dir.path(), Arc::new(PlatformKeyStore::new(slot)));

        app.start().await;

        assert_eq!(app.machines()[0].status, Status::PairAgain);
        assert_eq!(*lock(&seen), [Status::PairAgain]);
        assert_eq!(*lock(&writes), 0, "no key is made before the user pairs");
        assert!(lock(&app.loops).is_empty(), "no machine is dialed");
    }
}

#[tokio::test(start_paused = true)]
async fn a_key_store_that_fails_is_asked_again_and_its_error_shown() {
    let dir = tempfile::tempdir().unwrap();
    let slot = ScriptedSlot::default();
    lock(&slot.answers).extend([
        Err("the Android key store could not read the device key".into()),
        Err("the Android key store could not read the device key".into()),
        Ok(Stored::Unreadable),
    ]);
    let (loads, writes) = (slot.loads.clone(), slot.writes.clone());
    let (app, seen) = app_with_machine(dir.path(), Arc::new(PlatformKeyStore::new(slot)));

    app.start().await;

    let waiting = |retry_in_ms| Status::Waiting {
        error: "the Android key store could not read the device key".into(),
        retry_in_ms,
    };
    assert_eq!(
        *lock(&seen),
        [waiting(1000), waiting(2000), Status::PairAgain]
    );
    assert_eq!(*lock(&loads), 3);
    assert_eq!(*lock(&writes), 0, "a failed read never replaces the key");
}

/// Records the thread each call runs on.
#[derive(Default)]
struct ThreadKeys(Mutex<Vec<ThreadId>>);

impl DeviceKeyStore for ThreadKeys {
    fn stored_key(&self) -> Result<Option<StaticKey>, KeyError> {
        lock(&self.0).push(std::thread::current().id());
        Ok(None)
    }

    fn device_key(&self) -> Result<StaticKey, KeyError> {
        lock(&self.0).push(std::thread::current().id());
        StaticKey::generate()
    }
}

#[tokio::test(flavor = "current_thread")]
async fn the_key_store_is_called_off_the_runtime() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Arc::new(ThreadKeys::default());
    let app = App::new(
        &dir.path().join("machines.json"),
        keys.clone(),
        timing(),
        || {},
        |_| {},
    );
    app.start().await;
    // A pairing reaches the key store before it dials; the offer here fails after that.
    let offer = PairingOffer {
        relay_url: "ws://127.0.0.1:9".into(),
        machine_id: "66687aadf862bd776c8fc18b8e9f8e20089714856ee233b3902a591d0d5f2925".into(),
        server_key: StaticKey::generate().unwrap().public(),
        offer_id: "pair-0123456789abcdef".into(),
        secret: poimen_link::OfferSecret::from_bytes([7; 32]),
        expires_at: now_ms() + 60_000,
    };
    let _ = app.pair_start(&offer.to_uri(), "Pixel 9").await;
    let calls = lock(&keys.0).clone();
    assert_eq!(calls.len(), 2);
    assert!(calls.iter().all(|id| *id != std::thread::current().id()));
}

/// A store that holds one key and counts what made or replaced it.
struct HeldKey(StaticKey, Mutex<usize>);

impl DeviceKeyStore for HeldKey {
    fn stored_key(&self) -> Result<Option<StaticKey>, KeyError> {
        Ok(Some(self.0.clone()))
    }

    fn device_key(&self) -> Result<StaticKey, KeyError> {
        *lock(&self.1) += 1;
        Ok(self.0.clone())
    }
}

fn held_key() -> Arc<HeldKey> {
    Arc::new(HeldKey(StaticKey::generate().unwrap(), Mutex::default()))
}

/// What a connection of the machine reports: connected, seen and a list with a blocked agent.
fn reports() -> [Report; 3] {
    let terminals = json!({ "terminals": [
        { "id": "t1", "name": "t1", "agent": { "status": "blocked", "agent": "claude" } }
    ] });
    [
        Report::Status(Status::Connected {
            version: "0.68.3".into(),
        }),
        Report::Seen,
        Report::Data(Data::Answer {
            method: "terminal.list".into(),
            result: terminals,
        }),
    ]
}

#[tokio::test]
async fn a_removed_machine_loses_its_loop_and_state_and_a_late_report_brings_nothing_back() {
    let dir = tempfile::tempdir().unwrap();
    let keys = held_key();
    let (app, _) = app_with_machine(dir.path(), keys.clone());
    let book = dir.path().join("machines.json");
    let machine = lock(&app.book).get("m1").unwrap().clone();
    let live = Arc::new(Mutex::new(true));
    let mut report = app.reporter(&machine, live.clone());
    let task = tokio::spawn(std::future::pending::<()>());
    let ended = task.abort_handle();
    lock(&app.loops).insert("m1".into(), Loop { task, live });
    let (calls, mut calls_rx) = mpsc::unbounded_channel();
    lock(&app.calls).insert("m1".into(), calls);
    reports().into_iter().for_each(&mut report);
    assert!(!app.machine_data().is_empty());

    app.remove("m1").unwrap();
    reports().into_iter().for_each(&mut report);

    tokio::task::yield_now().await;
    assert!(ended.is_finished(), "the connection loop ended");
    assert!(calls_rx.recv().await.is_none(), "no call reaches it");
    assert!(app.machines().is_empty());
    assert!(app.machine_data().is_empty());
    assert!(lock(&app.statuses).is_empty());
    assert!(lock(&app.connections).is_empty());
    assert!(lock(&app.seen).is_empty());
    // Notification state too: the next first list announces nothing.
    let mut watch = lock(&app.watch);
    let Report::Data(Data::Answer { method, mut result }) = reports()[2].clone() else {
        unreachable!()
    };
    result["terminals"][0]["agent"]["status"] = json!("done");
    let next = Data::Answer { method, result };
    assert!(watch.observe("m1", "Studio", &next).is_empty());
    drop(watch);
    assert!(MachineBook::load(&book).machines().is_empty());
    assert_eq!(*lock(&keys.1), 0, "the device key is not touched");
    assert_eq!(app.remove("m1"), Ok(()), "removing again is no error");
}

#[tokio::test]
async fn a_machine_removed_while_the_app_waits_for_the_key_is_never_dialed() {
    let dir = tempfile::tempdir().unwrap();
    let slot = ScriptedSlot::default();
    lock(&slot.answers).push_back(Err("the key store is busy".into()));
    let key = StaticKey::generate().unwrap();
    lock(&slot.answers).push_back(Ok(Stored::Missing));
    let (app, _) = app_with_machine(dir.path(), Arc::new(PlatformKeyStore::new(slot)));
    let machine = lock(&app.book).get("m1").unwrap().clone();

    app.remove("m1").unwrap();
    app.start().await;
    // Also a start that had read the book before the remove.
    app.connect(machine, key);

    assert!(lock(&app.loops).is_empty());
    assert!(lock(&app.calls).is_empty());
    assert!(app.machines().is_empty());
}

#[tokio::test]
async fn a_book_that_cannot_be_written_keeps_the_machine_connected() {
    let dir = tempfile::tempdir().unwrap();
    let (app, _) = app_with_machine(dir.path(), held_key());
    app.start().await;
    std::fs::create_dir(dir.path().join("machines.json.partial")).unwrap();

    let error = app.remove("m1").unwrap_err();

    assert!(
        error.starts_with("the machine could not be removed: "),
        "{error}"
    );
    assert_eq!(app.machines()[0].machine_id, "m1");
    assert!(!lock(&app.loops)["m1"].task.is_finished());
    assert!(*lock(&lock(&app.loops)["m1"].live));
    assert!(lock(&app.calls).contains_key("m1"));
}

#[tokio::test]
async fn a_waiting_machine_is_listed_with_the_time_of_its_next_attempt() {
    let dir = tempfile::tempdir().unwrap();
    let (app, _) = app_with_machine(dir.path(), held_key());
    let machine = lock(&app.book).get("m1").unwrap().clone();
    let mut report = app.reporter(&machine, Arc::new(Mutex::new(true)));
    assert_eq!(app.machines()[0].retry_at, None);

    let before = now_ms();
    report(Report::Status(Status::Waiting {
        error: "x".into(),
        retry_in_ms: 4000,
    }));
    let after = now_ms();
    let retry_at = app.machines()[0].retry_at.unwrap();
    assert!((before + 4000..=after + 4000).contains(&retry_at));

    report(Report::Status(Status::Connecting));
    assert_eq!(app.machines()[0].retry_at, None);
}

/// An app without machines and an offer whose relay takes the connection and never answers.
async fn silent_relay(dir: &Path) -> (Arc<App>, PairingOffer, tokio::net::TcpListener) {
    let relay = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let app = App::new(
        &dir.join("machines.json"),
        held_key(),
        timing(),
        || {},
        |_| {},
    );
    let offer = PairingOffer {
        relay_url: format!("ws://{}", relay.local_addr().unwrap()),
        machine_id: "66687aadf862bd776c8fc18b8e9f8e20089714856ee233b3902a591d0d5f2925".into(),
        server_key: StaticKey::generate().unwrap().public(),
        offer_id: "pair-0123456789abcdef".into(),
        secret: poimen_link::OfferSecret::from_bytes([7; 32]),
        expires_at: now_ms() + 300_000,
    };
    (app, offer, relay)
}

/// Less than a step through the relay takes to time out: the step ended by the cancel.
const SOON: Duration = Duration::from_secs(5);

#[tokio::test]
async fn a_pairing_cancelled_in_its_handshake_ends_at_once_and_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (app, offer, relay) = silent_relay(dir.path()).await;
    let uri = offer.to_uri();
    let start = tokio::spawn({
        let (app, uri) = (app.clone(), uri.clone());
        async move { app.pair_start(&uri, "Pixel 9").await }
    });
    let _connection = relay.accept().await.unwrap();

    app.pair_cancel(&uri);

    let ended = tokio::time::timeout(SOON, start).await.unwrap().unwrap();
    assert_eq!(ended.unwrap_err(), "the pairing was cancelled");
    assert!(lock(&app.pairings).is_empty());
    assert!(app.pair_wait(&offer.offer_id).await.is_err());
}

#[tokio::test]
async fn a_new_pairing_of_an_offer_ends_the_earlier_one_and_stays_itself() {
    let dir = tempfile::tempdir().unwrap();
    let (app, offer, relay) = silent_relay(dir.path()).await;
    let start = || {
        let (app, uri) = (app.clone(), offer.to_uri());
        tokio::spawn(async move { app.pair_start(&uri, "Pixel 9").await })
    };
    let first = start();
    let _first = relay.accept().await.unwrap();
    let second = start();

    let ended = tokio::time::timeout(SOON, first).await.unwrap().unwrap();

    assert_eq!(ended.unwrap_err(), "the pairing was cancelled");
    assert!(lock(&app.pairings).contains_key(&offer.offer_id));
    assert!(!second.is_finished());
    app.pair_cancel(&offer.to_uri());
    let ended = tokio::time::timeout(SOON, second).await.unwrap().unwrap();
    assert_eq!(ended.unwrap_err(), "the pairing was cancelled");
}
