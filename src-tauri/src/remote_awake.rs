//! Keeping this machine awake while a connected machine works (#2399): with `agents.keepAwake` on
//! in this machine's config, the app holds a sleep inhibitor while a connected machine reports
//! `server.awake_changed` `{awake: true}` (its server holds one for its own agents, #987).
//!
//! The holder is the app, not the local server: the connections to the machines live in the app,
//! so the hold lasts only while the app runs. The helper is the server's (`caffeinate -i`,
//! `systemd-inhibit`, PowerShell): only system sleep is prevented, the display may sleep and the
//! screen saver may start. It waits on a pipe from the app, so a release and an ending app end
//! it. No delay of its own: a machine's server lets go a minute after its last agent stopped.

use std::collections::BTreeSet;
use std::process::Child;
use std::sync::{Mutex, MutexGuard};

use serde_json::Value;

/// Whether `agents.keepAwake` is on; read at every change, so a switch takes effect at once.
type Wanted = Box<dyn Fn() -> bool + Send + Sync>;

pub struct RemoteAwake {
    state: Mutex<Held>,
    wanted: Wanted,
    command: Vec<String>,
}

#[derive(Default)]
struct Held {
    /// The connected machines that report awake.
    awake: BTreeSet<String>,
    holder: Option<Child>,
    /// The spawn failure was logged.
    failed: bool,
}

impl Held {
    fn release(&mut self) {
        if let Some(mut child) = self.holder.take() {
            // Closing the pipe ends the helper's command; the kill is for a helper that does not
            // wait on it.
            drop(child.stdin.take());
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.release();
    }
}

impl Default for RemoteAwake {
    /// Reads the setting from this machine's config and holds with the platform's helper.
    fn default() -> Self {
        Self::new(
            Box::new(|| {
                crate::home_dir()
                    .and_then(|home| {
                        std::fs::read_to_string(poimen_core::settings::config_path(&home)).ok()
                    })
                    .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                    .is_some_and(|root| poimen_core::keep_awake::keep_awake(&root).unwrap_or(false))
            }),
            poimen_core::keep_awake::platform_command(),
        )
    }
}

impl RemoteAwake {
    pub fn new(wanted: Wanted, command: Vec<String>) -> Self {
        Self {
            state: Mutex::new(Held::default()),
            wanted,
            command,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// An event of `machine`; only `server.awake_changed` counts.
    pub fn on_event(&self, machine: &str, kind: &str, data: &Value) {
        if kind != "server.awake_changed" {
            return;
        }
        let awake = data.get("awake").and_then(Value::as_bool) == Some(true);
        let mut held = self.lock();
        if awake {
            held.awake.insert(machine.to_owned());
        } else {
            held.awake.remove(machine);
        }
        self.apply(&mut held);
    }

    /// A new state of `machine`: one that is not connected no longer counts (a connected one says
    /// again on subscribe whether it is awake).
    pub fn on_state(&self, machine: &str, connected: bool) {
        if connected {
            return;
        }
        let mut held = self.lock();
        held.awake.remove(machine);
        self.apply(&mut held);
    }

    /// Only the machines of `names` are configured; the others no longer count.
    pub fn retain(&self, names: &[&str]) {
        let mut held = self.lock();
        held.awake.retain(|m| names.contains(&m.as_str()));
        self.apply(&mut held);
    }

    /// The setting may have changed: hold or release accordingly.
    pub fn refresh(&self) {
        let mut held = self.lock();
        self.apply(&mut held);
    }

    #[cfg(test)]
    fn held(&self) -> bool {
        self.lock().holder.is_some()
    }

    fn apply(&self, held: &mut Held) {
        let want = !held.awake.is_empty() && (self.wanted)();
        // A helper that ended by itself does not hold.
        if let Some(child) = held.holder.as_mut()
            && !matches!(child.try_wait(), Ok(None))
        {
            held.release();
        }
        match (want, held.holder.is_some()) {
            (true, false) => match poimen_core::keep_awake::spawn(&self.command) {
                Ok(child) => {
                    held.holder = Some(child);
                    held.failed = false;
                }
                Err(e) => {
                    if !held.failed {
                        eprintln!("poimen: keeping this machine awake failed: {e}");
                        held.failed = true;
                    }
                }
            },
            (false, true) => held.release(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// A helper that waits on its standard input like the real one, and a switch for the setting.
    fn awake(on: bool) -> (RemoteAwake, Arc<AtomicBool>) {
        let wanted = Arc::new(AtomicBool::new(on));
        let w = wanted.clone();
        let command = if cfg!(windows) {
            vec![
                "powershell".into(),
                "-NoProfile".into(),
                "-Command".into(),
                "[void][Console]::In.ReadToEnd()".into(),
            ]
        } else {
            vec!["sh".into(), "-c".into(), "cat >/dev/null".into()]
        };
        (
            RemoteAwake::new(Box::new(move || w.load(Ordering::SeqCst)), command),
            wanted,
        )
    }

    fn report(a: &RemoteAwake, machine: &str, on: bool) {
        a.on_event(machine, "server.awake_changed", &json!({ "awake": on }));
    }

    #[test]
    fn holds_while_a_connected_machine_is_awake_and_lets_go_when_none_is() {
        let (a, _) = awake(true);
        assert!(!a.held());
        report(&a, "ergon", true);
        assert!(a.held());
        report(&a, "other", true);
        report(&a, "ergon", false);
        assert!(a.held(), "another machine is still awake");
        report(&a, "other", false);
        assert!(!a.held());
    }

    #[test]
    fn other_events_and_a_missing_flag_do_not_hold() {
        let (a, _) = awake(true);
        a.on_event(
            "ergon",
            "terminal.agent_status_changed",
            &json!({ "awake": true }),
        );
        assert!(!a.held());
        a.on_event("ergon", "server.awake_changed", &json!({}));
        assert!(!a.held());
    }

    #[test]
    fn an_offline_or_removed_machine_no_longer_counts() {
        let (a, _) = awake(true);
        report(&a, "ergon", true);
        a.on_state("ergon", true);
        assert!(a.held(), "connected keeps its report");
        a.on_state("ergon", false);
        assert!(!a.held());

        report(&a, "ergon", true);
        a.retain(&["other"]);
        assert!(!a.held());
    }

    #[test]
    fn follows_the_setting() {
        let (a, wanted) = awake(false);
        report(&a, "ergon", true);
        assert!(!a.held(), "off: no hold");
        wanted.store(true, Ordering::SeqCst);
        a.refresh();
        assert!(a.held());
        wanted.store(false, Ordering::SeqCst);
        a.refresh();
        assert!(!a.held());
    }

    #[test]
    fn a_helper_that_cannot_start_does_not_hold() {
        let a = RemoteAwake::new(Box::new(|| true), vec!["poimen-no-such-helper-2399".into()]);
        report(&a, "ergon", true);
        assert!(!a.held());
    }
}
