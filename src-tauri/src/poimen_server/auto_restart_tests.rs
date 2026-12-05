use super::*;
use std::cell::{Cell, RefCell};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A server on a fake socket: `shutdown` makes it absent, `spawn` brings up `next`. No real server
/// is started or stopped.
struct Fake {
    now: RefCell<Ping>,
    next: Ping,
    survey: Result<Survey, String>,
    shutdown_fails: bool,
    /// Another poimen starts this server right after the old one stopped (seen from the 2nd ping).
    raced: Option<Ping>,
    pings_after_stop: Cell<usize>,
    surveyed: Cell<usize>,
    /// `keep_terminals` of every shutdown asked for.
    shutdowns: RefCell<Vec<bool>>,
    spawned: Cell<usize>,
    clock: Cell<Duration>,
}

impl Fake {
    fn outdated(survey: Survey) -> Self {
        Self {
            now: RefCell::new(Ping::Outdated {
                running: "0.11.0".into(),
            }),
            next: Ping::Answers,
            survey: Ok(survey),
            shutdown_fails: false,
            raced: None,
            pings_after_stop: Cell::new(0),
            surveyed: Cell::new(0),
            shutdowns: RefCell::new(Vec::new()),
            spawned: Cell::new(0),
            clock: Cell::new(Duration::ZERO),
        }
    }

    fn running(ping: Ping) -> Self {
        let fake = Self::outdated(Survey::default());
        fake.now.replace(ping);
        fake
    }

    fn stopped_nothing(&self) -> bool {
        self.shutdowns.borrow().is_empty() && self.spawned.get() == 0
    }
}

impl Runner for Fake {
    fn ping(&self) -> Ping {
        if !self.shutdowns.borrow().is_empty() {
            let n = self.pings_after_stop.get();
            self.pings_after_stop.set(n + 1);
            if let (Some(raced), 1..) = (&self.raced, n) {
                self.now.replace(raced.clone());
            }
        }
        self.now.borrow().clone()
    }
    fn resolve(&self) -> Option<PathBuf> {
        Some(PathBuf::from("/bundle/poimen-server"))
    }
    fn spawn(&self, _: &Path) -> io::Result<()> {
        self.spawned.set(self.spawned.get() + 1);
        self.now.replace(self.next.clone());
        Ok(())
    }
    fn shutdown(&self, keep_terminals: bool) -> Result<(), String> {
        self.shutdowns.borrow_mut().push(keep_terminals);
        if self.shutdown_fails {
            return Err("unknown_method".into());
        }
        self.now.replace(Ping::Absent);
        Ok(())
    }
    fn sleep(&self, d: Duration) {
        self.clock.set(self.clock.get() + d);
    }
    fn now(&self) -> Duration {
        self.clock.get()
    }
}

impl Surveyor for Fake {
    fn survey(&self) -> Result<Survey, String> {
        self.surveyed.set(self.surveyed.get() + 1);
        self.survey.clone()
    }
}

fn kept(names: &[&str]) -> Survey {
    Survey {
        terminals: names.iter().map(|n| (n.to_string(), true)).collect(),
        ..Survey::default()
    }
}

#[test]
fn an_outdated_server_whose_terminals_all_survive_is_restarted_keeping_them() {
    let fake = Fake::outdated(kept(&["build", "claude"]));
    assert_eq!(auto_restart(&fake), Ok(Auto::Restarted));
    assert_eq!(
        fake.surveyed.get(),
        1,
        "decides after reading the running server"
    );
    assert_eq!(*fake.shutdowns.borrow(), vec![true]);
    assert_eq!(fake.spawned.get(), 1);
}

#[test]
fn an_outdated_server_without_a_terminal_is_restarted() {
    let fake = Fake::outdated(Survey::default());
    assert_eq!(auto_restart(&fake), Ok(Auto::Restarted));
    assert_eq!(*fake.shutdowns.borrow(), vec![true]);
}

#[test]
fn a_terminal_that_would_end_holds_the_restart() {
    let mut survey = kept(&["build"]);
    survey.terminals.push(("old shell".into(), false));
    let fake = Fake::outdated(survey);
    let Ok(Auto::Held(reason)) = auto_restart(&fake) else {
        panic!("expected a held restart");
    };
    assert!(reason.contains("old shell"), "{reason}");
    assert!(fake.stopped_nothing());
}

#[test]
fn an_active_grant_holds_the_restart() {
    let fake = Fake::outdated(Survey {
        grants: 1,
        ..kept(&["lead"])
    });
    assert!(matches!(auto_restart(&fake), Ok(Auto::Held(r)) if r.contains("grant")));
    assert!(fake.stopped_nothing());
}

#[test]
fn a_waiting_client_other_than_the_app_holds_the_restart() {
    for kind in [ClientKind::Unknown, ClientKind::Tui, ClientKind::Cli] {
        let fake = Fake::outdated(Survey {
            watchers: vec![kind],
            ..kept(&["lead"])
        });
        assert!(
            matches!(auto_restart(&fake), Ok(Auto::Held(r)) if r.contains("wait")),
            "{kind:?}"
        );
        assert!(fake.stopped_nothing());
    }
}

#[test]
fn a_server_that_cannot_be_read_is_not_restarted() {
    let mut fake = Fake::outdated(Survey::default());
    fake.survey = Err("connection reset".into());
    assert!(matches!(auto_restart(&fake), Ok(Auto::Held(r)) if r.contains("connection reset")));
    assert!(fake.stopped_nothing());
}

#[test]
fn a_current_newer_or_incompatible_server_is_never_restarted_or_surveyed() {
    for ping in [
        Ping::Answers,
        Ping::Absent,
        Ping::Incompatible {
            running: "0.5.0".into(),
            protocol: 2,
        },
        Ping::Denied("denied".into()),
    ] {
        let fake = Fake::running(ping.clone());
        assert!(matches!(auto_restart(&fake), Ok(Auto::Held(_))), "{ping:?}");
        assert_eq!(fake.surveyed.get(), 0, "{ping:?}");
        assert!(fake.stopped_nothing(), "{ping:?}");
    }
}

#[test]
fn a_failed_shutdown_is_an_error_and_starts_nothing() {
    let mut fake = Fake::outdated(Survey::default());
    fake.shutdown_fails = true;
    assert!(matches!(auto_restart(&fake), Err(StartError::Shutdown(_))));
    assert_eq!(fake.spawned.get(), 0);
}

#[test]
fn a_server_still_outdated_after_the_restart_is_reported() {
    let mut fake = Fake::outdated(Survey::default());
    fake.raced = Some(Ping::Outdated {
        running: "0.11.0".into(),
    });
    let result = auto_restart(&fake);
    assert!(
        matches!(&result, Ok(Auto::StillOutdated(r)) if r.contains("0.11.0")),
        "{result:?}"
    );
}

#[test]
fn the_reason_names_the_terminals_that_would_end() {
    let survey = Survey {
        terminals: vec![("a".into(), false), ("b".into(), true), ("c".into(), false)],
        ..Survey::default()
    };
    assert_eq!(
        survey.held_by().as_deref(),
        Some("a restart would end 2 terminal(s): a, c")
    );
    assert_eq!(kept(&["b"]).held_by(), None);
}
