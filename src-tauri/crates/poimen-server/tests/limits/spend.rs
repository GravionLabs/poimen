//! `limits.spend` (#1809): the budgets of opencode's providers.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Receiver;

use poimen_client::ClientError;
use serde_json::{Value, json};

use super::*;

/// Noon UTC on the 15th.
const DECEMBER: u64 = 1_797_336_000_000;
const JANUARY: u64 = 1_800_014_400_000;
const FEBRUARY: u64 = 1_802_692_800_000;
const CONFIG: &str =
    r#"{"limits":{"budgets":[{"provider":"anthropic","amount":50,"period":"month"}]}}"#;

struct Env {
    dir: ServerDir,
    clock: Arc<AtomicU64>,
}

/// A server of an [`Env`], read once, with a subscribed client.
struct Running {
    client: Client,
    sweep: Box<dyn Fn(Instant) + Send + Sync>,
    changed: Receiver<()>,
    down: Receiver<()>,
}

impl Env {
    fn new() -> Self {
        let env = Self {
            dir: ServerDir::new("poimen-spend-"),
            clock: Arc::new(AtomicU64::new(DECEMBER)),
        };
        env.configure(CONFIG);
        env
    }

    fn configure(&self, text: &str) {
        let path = poimen_core::settings::config_path(&self.dir.join("home"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn state(&self, name: &str) -> std::path::PathBuf {
        self.dir.join("state").join(name)
    }

    /// Server number `n`; all of them share the state directory.
    fn start(&self, n: u32) -> Running {
        let config = Config {
            socket: self.dir.join(format!("run{n}")).join("server.sock"),
            state_file: self.state("server.json"),
            history_dir: self.state("history"),
            scrollback: 1000,
            home: Some(self.dir.join("home")),
            pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
        };
        let server = ServerDir::bind_after_restart(&config);
        server.set_limit_source(Arc::new(Window5h {
            percent: Mutex::new(40.0),
            resets_at: None,
        }));
        let clock = Arc::clone(&self.clock);
        server.set_clock(move || clock.load(Ordering::SeqCst));
        let (tx, down) = channel();
        server.on_shutdown(move || {
            let _ = tx.send(());
        });
        let sweep = Box::new(server.limits_sweeper());
        self.dir.serve(server);
        let client = Client::new(&config.socket);
        let events = client
            .subscribe_as(Some(ClientInfo {
                kind: ClientKind::App,
                pid: std::process::id(),
            }))
            .unwrap();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for event in events.flatten() {
                if event == (Event::LimitsChanged {}) {
                    let _ = tx.send(());
                }
            }
        });
        sweep(Instant::now());
        // One for the budget, one for the Claude login.
        changed(&rx);
        changed(&rx);
        Running {
            client,
            sweep,
            changed: rx,
            down,
        }
    }
}

impl Running {
    fn spend(
        &self,
        id: &str,
        provider: &str,
        cost: f64,
        completed_at: u64,
    ) -> Result<Value, ClientError> {
        self.client.request(
            "limits.spend",
            json!({"message_id": id, "provider": provider, "cost": cost, "completed_at": completed_at}),
        )
    }

    /// The use of the one budget.
    fn used(&self) -> f64 {
        let snap = self.client.limits().unwrap();
        let account = snap.find("opencode", "anthropic").unwrap();
        assert_eq!(account.readings.len(), 1);
        assert_eq!(account.readings[0].window, "budget_month");
        account.readings[0].utilization.unwrap()
    }

    fn stop(self) {
        self.client.shutdown().unwrap();
        self.down.recv_timeout(Duration::from_secs(10)).unwrap();
    }
}

#[test]
fn the_spend_of_a_budget_is_a_window_that_passes_its_amount() {
    let env = Env::new();
    let server = env.start(1);
    assert_eq!(server.used(), 0.0);
    for (id, cost, used) in [("m1", 49.5, 0.99), ("m2", 0.5, 1.0), ("m3", 25.0, 1.5)] {
        server.spend(id, "anthropic", cost, DECEMBER).unwrap();
        changed(&server.changed);
        assert_eq!(server.used(), used);
    }
    server.spend("m1", "anthropic", 49.5, DECEMBER).unwrap();
    assert_eq!(server.used(), 1.5, "a message counts once");
    let snap = server.client.limits().unwrap();
    let reading = &snap.find("opencode", "anthropic").unwrap().readings[0];
    let resets = reading.resets_at.as_deref().unwrap();
    // Local midnight, so either day in UTC.
    assert!(
        resets.starts_with("2026-12-31") || resets.starts_with("2027-01-01"),
        "{resets}"
    );

    // A provider without a budget leaves no trace, and an invalid cost is refused.
    server.spend("m4", "openai", 1.0, DECEMBER).unwrap();
    assert!(server.spend("m5", "anthropic", -1.0, DECEMBER).is_err());
    assert_eq!(server.client.limits().unwrap(), snap);
    let file = std::fs::read_to_string(env.state("spend.json")).unwrap();
    assert!(!file.contains("openai"), "{file}");

    // Without the budget the window goes, and what was spent of it.
    env.configure("{}");
    (server.sweep)(Instant::now());
    changed(&server.changed);
    assert!(
        server
            .client
            .limits()
            .unwrap()
            .find("opencode", "anthropic")
            .is_none()
    );
    let file = std::fs::read_to_string(env.state("spend.json")).unwrap();
    assert_eq!(file, "[]");
}

#[test]
fn a_restart_keeps_the_spend_and_the_end_of_the_period_drops_it() {
    let env = Env::new();
    let server = env.start(1);
    server.spend("m1", "anthropic", 25.0, DECEMBER).unwrap();
    server.stop();

    let server = env.start(2);
    assert_eq!(server.used(), 0.5);
    server.spend("m1", "anthropic", 25.0, DECEMBER).unwrap();
    assert_eq!(server.used(), 0.5, "counted before the restart");

    // The month ends while the server runs; a message of the old one does not count again.
    env.clock.store(JANUARY, Ordering::SeqCst);
    (server.sweep)(Instant::now());
    changed(&server.changed);
    assert_eq!(server.used(), 0.0);
    server.spend("m1", "anthropic", 25.0, DECEMBER).unwrap();
    assert_eq!(server.used(), 0.0);
    server.spend("m2", "anthropic", 10.0, JANUARY).unwrap();
    assert_eq!(server.used(), 0.2);
    server.stop();

    // It ends while none runs.
    env.clock.store(FEBRUARY, Ordering::SeqCst);
    let server = env.start(3);
    assert_eq!(server.used(), 0.0);
}

#[test]
fn a_corrupt_file_counts_as_empty_and_is_logged() {
    let env = Env::new();
    std::fs::create_dir_all(env.dir.join("state")).unwrap();
    std::fs::write(env.state("spend.json"), "[{").unwrap();
    let server = env.start(1);
    assert_eq!(server.used(), 0.0);
    let log = std::fs::read_to_string(env.state("server.log")).unwrap();
    assert!(log.contains("spend.json counts as empty"), "{log}");
    server.spend("m1", "anthropic", 25.0, DECEMBER).unwrap();
    assert_eq!(server.used(), 0.5);
    server.stop();
    assert_eq!(env.start(2).used(), 0.5);
}
