//! The limits of Codex, read from the session file of a finished agent: no request, no file of a
//! credential.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Receiver;

use serde_json::json;

use super::*;

/// 2026-12-24T09:00:00Z, after the line of the fixture and before its windows reset.
const NOW: u64 = 1_798_102_800_000;
/// Just after the 5-hour window of the fixture reset, and after the 7-day one.
const AFTER_FIVE_HOURS: u64 = 1_798_117_200_000;
const AFTER_SEVEN_DAYS: u64 = 1_798_704_000_000;
const SESSION: &str = "019b5c2e-7a10-7c43-9d1e-5f0a6b7c8d90";
const FIXTURE: &str = include_str!("../../../../poimen-core/fixtures/codex-rollout.jsonl");

/// Counts the harnesses it was asked for.
#[derive(Default)]
struct Asked(Mutex<Vec<String>>);

impl LimitSource for Asked {
    fn read(&self, agent: &str, _login: &Login, _home: &Path) -> Result<Vec<Window>, String> {
        self.0.lock().unwrap().push(agent.to_owned());
        Ok(Vec::new())
    }
}

struct Env {
    _dir: ServerDir,
    client: Client,
    sweep: Box<dyn Fn(Instant) + Send + Sync>,
    changed: Receiver<()>,
    clock: Arc<AtomicU64>,
    asked: Arc<Asked>,
    file: PathBuf,
    terminal: String,
    seq: AtomicU64,
}

impl Env {
    /// A server with one terminal and the session file of the fixture.
    fn new() -> Self {
        let dir = ServerDir::new("poimen-limits-codex-");
        let home = dir.join("home");
        let day = home.join(".codex/sessions/2026/12/24");
        std::fs::create_dir_all(&day).unwrap();
        let file = day.join(format!("rollout-2026-12-24T09-15-02-{SESSION}.jsonl"));
        std::fs::write(&file, FIXTURE).unwrap();
        let config = Config {
            socket: dir.join("run").join("server.sock"),
            state_file: dir.join("state").join("server.json"),
            history_dir: dir.join("state").join("history"),
            scrollback: 1000,
            home: Some(home.clone()),
            pty_host: crate::server_dir::pty_host(&dir),
        };
        let server = Server::bind(config.clone()).unwrap();
        let asked = Arc::new(Asked::default());
        server.set_limit_source(asked.clone());
        let clock = Arc::new(AtomicU64::new(NOW));
        let now = Arc::clone(&clock);
        server.set_clock(move || now.load(Ordering::SeqCst));
        let sweep = Box::new(server.limits_sweeper());
        dir.serve(server);
        let client = Client::new(&config.socket);
        let space = client
            .create_space("api", &home.display().to_string())
            .unwrap();
        let terminal = client
            .create_terminal(&TerminalCreate {
                space_id: space.id,
                command: Some(vec!["sh".into()]),
                ..Default::default()
            })
            .unwrap()
            .id;
        let events = client
            .subscribe_as(Some(ClientInfo {
                kind: ClientKind::App,
                pid: std::process::id(),
            }))
            .unwrap();
        let (tx, changed) = channel();
        std::thread::spawn(move || {
            for event in events.flatten() {
                if event == (Event::LimitsChanged {}) {
                    let _ = tx.send(());
                }
            }
        });
        Self {
            _dir: dir,
            client,
            sweep,
            changed,
            clock,
            asked,
            file,
            terminal,
            seq: AtomicU64::new(1),
        }
    }

    fn report(&self, status: &str) {
        self.client
            .request(
                "terminal.report_agent",
                json!({"terminal_id": self.terminal, "status": status, "agent": "codex",
                       "session_id": SESSION, "seq": self.seq.fetch_add(1, Ordering::SeqCst)}),
            )
            .unwrap();
    }

    fn sweep(&self) {
        (self.sweep)(Instant::now());
    }

    /// The readings of Codex as window, use, reset time and read time; `None` without the account.
    fn codex(&self) -> Option<Vec<(String, f64, String, u64)>> {
        let snap = self.client.limits().unwrap();
        let account = snap.find("codex", "default")?;
        Some(
            account
                .readings
                .iter()
                .map(|r| {
                    (
                        r.window.clone(),
                        r.utilization.unwrap(),
                        r.resets_at.clone().unwrap(),
                        r.read_at,
                    )
                })
                .collect(),
        )
    }

    /// Appends a line with a 5-hour window at `percent`, at 08:30.
    fn append(&self, percent: f64) {
        let line = json!({"timestamp": "2026-12-24T08:30:00Z", "type": "event_msg", "payload": {
            "type": "token_count", "rate_limits": {"limit_id": "codex", "primary": {
                "used_percent": percent, "window_minutes": 300, "resets_at": 1_798_117_200}}}});
        let text = std::fs::read_to_string(&self.file).unwrap();
        std::fs::write(&self.file, format!("{text}{line}\n")).unwrap();
    }

    fn announced(&self) {
        changed(&self.changed);
    }

    /// The sweeps are synchronous, so an event of the last one is on its way at the latest now.
    fn silent(&self) -> bool {
        self.changed
            .recv_timeout(Duration::from_millis(300))
            .is_err()
    }
}

fn window(
    name: &str,
    utilization: f64,
    resets_at: &str,
    read_at: u64,
) -> (String, f64, String, u64) {
    (name.into(), utilization, resets_at.into(), read_at)
}

#[test]
fn a_finished_codex_turn_shows_the_limits_of_its_session_file_until_they_reset() {
    let env = Env::new();
    // A working agent's file is not read.
    env.report("working");
    env.sweep();
    assert_eq!(env.codex(), None);

    env.report("done");
    env.sweep();
    env.announced();
    let five = "2026-12-24T13:00:00Z";
    let week = "2026-12-31T08:00:00Z";
    assert_eq!(
        env.codex().unwrap(),
        [
            window("five_hour", 0.42, five, 1_798_100_113_150),
            window("seven_day", 0.175, week, 1_798_100_113_150),
        ]
    );
    env.sweep();
    assert!(env.silent(), "an unchanged file changes nothing");

    env.append(60.0);
    env.sweep();
    env.announced();
    assert_eq!(
        env.codex().unwrap()[0],
        window("five_hour", 0.6, five, 1_798_101_000_000)
    );

    env.clock.store(AFTER_FIVE_HOURS, Ordering::SeqCst);
    env.sweep();
    env.announced();
    assert_eq!(
        env.codex().unwrap(),
        [window("seven_day", 0.175, week, 1_798_100_113_150)]
    );

    // A grown file does not bring a window back that has reset.
    env.append(70.0);
    env.sweep();
    assert_eq!(env.codex().unwrap().len(), 1);
    assert!(env.silent());

    env.clock.store(AFTER_SEVEN_DAYS, Ordering::SeqCst);
    env.sweep();
    env.announced();
    assert_eq!(env.codex(), None);
    assert!(
        !env.asked.0.lock().unwrap().iter().any(|a| a == "codex"),
        "codex is not asked"
    );
}

#[test]
fn a_session_without_a_file_or_a_snapshot_changes_nothing() {
    let env = Env::new();
    std::fs::remove_file(&env.file).unwrap();
    env.report("done");
    env.sweep();
    assert_eq!(env.codex(), None);

    // The file of an API key: no limits.
    let line = json!({"timestamp": "2026-12-24T08:30:00Z", "type": "event_msg",
                      "payload": {"type": "token_count", "rate_limits": null}});
    std::fs::write(&env.file, format!("{line}\n")).unwrap();
    env.report("done");
    env.sweep();
    assert_eq!(env.codex(), None);

    // The same session with limits is read: the file has grown.
    std::fs::write(&env.file, FIXTURE).unwrap();
    env.sweep();
    assert_eq!(env.codex().unwrap().len(), 2);
}
