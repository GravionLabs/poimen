use std::cell::{Cell, RefCell};
use std::io;
use std::path::PathBuf;

use super::*;
use crate::poimen_server::Ping;
use crate::test_dir::TestDir;

/// A server that is absent until it is spawned, unless the spawn fails.
struct Fake {
    ping: RefCell<Ping>,
    spawn_fails: bool,
    spawned: Cell<usize>,
    clock: Cell<Duration>,
}

impl Fake {
    fn absent() -> Self {
        Self {
            ping: RefCell::new(Ping::Absent),
            spawn_fails: false,
            spawned: Cell::new(0),
            clock: Cell::new(Duration::ZERO),
        }
    }
}

impl Runner for Fake {
    fn ping(&self) -> Ping {
        self.ping.borrow().clone()
    }
    fn resolve(&self) -> Option<PathBuf> {
        Some(PathBuf::from("poimen-server"))
    }
    fn spawn(&self, _program: &Path) -> io::Result<()> {
        if self.spawn_fails {
            return Err(io::Error::other("no such luck"));
        }
        self.spawned.set(self.spawned.get() + 1);
        *self.ping.borrow_mut() = Ping::Answers;
        Ok(())
    }
    fn shutdown(&self, _keep_terminals: bool) -> Result<(), String> {
        panic!("the recovery never stops a server")
    }
    fn sleep(&self, duration: Duration) {
        self.clock.set(self.clock.get() + duration);
    }
    fn now(&self) -> Duration {
        self.clock.get()
    }
}

const STARTED: &str = "2026-12-01T00:00:00Z server started, version 1.0.0, protocol 19, pid 1\n";
const STOPPED: &str = "2026-12-01T00:01:00Z server shutting down keeping the terminals\n";

fn log_of(text: &str) -> (TestDir, PathBuf) {
    let dir = TestDir::new("poimen-recovery-");
    let log = dir.join("server.log");
    std::fs::write(&log, text).unwrap();
    (dir, log)
}

fn run(fake: &Fake, log: &Path, last: &mut Option<Instant>) -> Recovery {
    recover(fake, log, last, Instant::now())
}

#[test]
fn a_crash_starts_the_server_and_names_the_log() {
    let (_dir, log) = log_of(&format!("{STARTED}{STOPPED}{STARTED}"));
    let (fake, mut last) = (Fake::absent(), None);
    let recovery = run(&fake, &log, &mut last);
    assert_eq!(recovery.state, "started");
    assert_eq!(recovery.status.unwrap().state, "started");
    assert_eq!(recovery.log, log.display().to_string());
    assert_eq!(fake.spawned.get(), 1);
    assert!(last.is_some());
}

#[test]
fn a_wanted_stop_starts_nothing() {
    let (_dir, log) = log_of(&format!("{STARTED}{STOPPED}"));
    let fake = Fake::absent();
    assert_eq!(run(&fake, &log, &mut None).state, "ignored");
    assert_eq!(fake.spawned.get(), 0);
}

#[test]
fn without_a_log_or_a_start_line_nothing_is_started() {
    let dir = TestDir::new("poimen-recovery-none-");
    let fake = Fake::absent();
    let missing = dir.join("server.log");
    assert_eq!(run(&fake, &missing, &mut None).state, "ignored");
    // A directory in place of the log cannot be read.
    std::fs::create_dir(&missing).unwrap();
    assert_eq!(run(&fake, &missing, &mut None).state, "ignored");
    let (_dir, log) = log_of("2026-12-01T00:00:00Z host terminal t1 server started, x\n");
    assert_eq!(run(&fake, &log, &mut None).state, "ignored");
    assert_eq!(fake.spawned.get(), 0);
}

#[test]
fn the_rotated_log_holds_the_start_of_a_log_that_just_moved() {
    let line = "2026-12-01T00:02:00Z host terminal t1 ended\n";
    let (dir, log) = log_of(line);
    std::fs::write(dir.join("server.log.1"), STARTED).unwrap();
    assert!(ended_unexpectedly(&log));
    std::fs::write(dir.join("server.log.1"), format!("{STARTED}{STOPPED}")).unwrap();
    assert!(!ended_unexpectedly(&log));
    std::fs::write(&log, STOPPED).unwrap();
    std::fs::write(dir.join("server.log.1"), STARTED).unwrap();
    assert!(!ended_unexpectedly(&log));
}

#[test]
fn a_second_end_within_ten_minutes_is_held_and_a_later_one_is_not() {
    let (_dir, log) = log_of(STARTED);
    let first = Instant::now();
    let mut last = None;
    assert_eq!(
        recover(&Fake::absent(), &log, &mut last, first).state,
        "started"
    );
    let fake = Fake::absent();
    let held = recover(
        &fake,
        &log,
        &mut last,
        first + WINDOW - Duration::from_secs(1),
    );
    assert_eq!(held.state, "held");
    assert!(held.reason.unwrap().contains(&log.display().to_string()));
    assert_eq!(fake.spawned.get(), 0);
    assert_eq!(last, Some(first));
    assert_eq!(
        recover(&fake, &log, &mut last, first + WINDOW).state,
        "started"
    );
    assert_eq!(fake.spawned.get(), 1);
}

#[test]
fn a_server_another_client_started_is_only_connected_to() {
    let (_dir, log) = log_of(STARTED);
    let fake = Fake::absent();
    *fake.ping.borrow_mut() = Ping::Answers;
    let mut last = None;
    let recovery = run(&fake, &log, &mut last);
    assert_eq!(recovery.state, "connected");
    assert_eq!(recovery.status.unwrap().state, "running");
    assert_eq!((fake.spawned.get(), last), (0, None));
}

#[test]
fn a_failed_start_says_why_and_is_not_repeated() {
    let (_dir, log) = log_of(STARTED);
    let fake = Fake {
        spawn_fails: true,
        ..Fake::absent()
    };
    let mut last = None;
    let failed = run(&fake, &log, &mut last);
    assert_eq!(failed.state, "failed");
    assert!(failed.reason.unwrap().contains("no such luck"));
    assert_eq!(failed.status, None);
    assert_eq!(run(&fake, &log, &mut last).state, "held");
}
