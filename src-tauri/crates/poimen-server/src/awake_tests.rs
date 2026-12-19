//! The lock order of `awake`, `inner` and `subscribers`: the three threads of the former deadlock
//! are stopped on the lock states they need, then let go.

use std::sync::{Arc, Mutex, TryLockError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use poimen_protocol::{ClientKind, Event};

use crate::{Config, PtyHost, Server, Shared, lock, now_millis};

/// The safety net of every wait below.
const LONG: Duration = Duration::from_secs(10);

/// A server that is not served, with `agents.keepAwake` on.
fn server(dir: &std::path::Path) -> Server {
    let home = dir.join("home");
    let config = poimen_core::settings::config_path(&home);
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(&config, r#"{"agents":{"keepAwake":true}}"#).unwrap();
    let server = Server::bind(Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: Some(home),
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    })
    .unwrap();
    // Not the runs of the machine the test runs on.
    server.set_events_dir(Some(dir.join("events")));
    server
}

fn taken<T>(mutex: &Mutex<T>) -> bool {
    matches!(mutex.try_lock(), Err(TryLockError::WouldBlock))
}

fn wait_until(what: &str, mut ok: impl FnMut() -> bool) {
    let deadline = Instant::now() + LONG;
    while !ok() {
        assert!(Instant::now() < deadline, "{what} never happened");
        thread::yield_now();
    }
}

#[test]
fn a_subscription_during_a_sweep_and_a_publish_under_inner_does_not_deadlock() {
    let dir = crate::test_dir::server_dir::ServerDir::new("pm-lo-");
    let server = server(&dir);
    let shared: &Arc<Shared> = &server.shared;

    let (locked_tx, locked) = mpsc::channel();
    let (go, go_rx) = mpsc::channel::<()>();
    let (published_tx, published) = mpsc::channel();
    let request = Arc::clone(shared);
    thread::spawn(move || {
        let inner = lock(&request.inner);
        locked_tx.send(()).unwrap();
        go_rx.recv().unwrap();
        request.publish(Event::ServerAwakeChanged { awake: false });
        drop(inner);
        published_tx.send(()).unwrap();
    });
    locked.recv_timeout(LONG).expect("inner is locked");

    let sweeper = Arc::clone(shared);
    thread::spawn(move || sweeper.awake_sweep(now_millis()));
    wait_until("the sweep holding awake", || taken(&shared.awake.state));

    let (subscribed_tx, subscribed) = mpsc::channel();
    let subscription = Arc::clone(shared);
    let (tx, _events) = mpsc::channel();
    thread::spawn(move || {
        subscription.add_subscriber(ClientKind::Tui, true, false, false, tx);
        subscribed_tx.send(()).unwrap();
    });
    let mut returned = false;
    wait_until("the subscription", || {
        returned = returned || subscribed.try_recv().is_ok();
        returned || taken(&shared.subscribers)
    });

    go.send(()).unwrap();
    published
        .recv_timeout(LONG)
        .expect("the publish under inner is stuck");
    if !returned {
        subscribed
            .recv_timeout(LONG)
            .expect("the subscription is stuck");
    }
}

/// The mirror follows a release too, not only a hold.
#[cfg(unix)]
#[test]
fn a_new_subscription_learns_the_hold_and_its_release() {
    let dir = crate::test_dir::server_dir::ServerDir::new("pm-mi-");
    let server = server(&dir);
    server.set_awake_command(vec!["sh".into(), "-c".into(), "cat >/dev/null".into()]);
    let shared = &server.shared;
    let learned = || {
        let (tx, events) = mpsc::channel();
        shared.add_subscriber(ClientKind::Tui, true, false, false, tx);
        events
            .try_iter()
            .find_map(|e| match e {
                Event::ServerAwakeChanged { awake } => Some(awake),
                _ => None,
            })
            .expect("server.awake_changed on subscribe")
    };
    assert!(!learned());

    // A run that was just seen running, so the sweep takes the hold.
    lock(&shared.awake.state).saw_run(Instant::now(), true);
    shared.awake_sweep(now_millis());
    assert!(learned());

    let config = poimen_core::settings::config_path(&dir.join("home"));
    std::fs::write(config, r#"{"agents":{"keepAwake":false}}"#).unwrap();
    shared.awake_sweep(now_millis());
    assert!(!learned());
}
