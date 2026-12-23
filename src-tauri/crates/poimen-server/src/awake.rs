//! Keeping the machine awake while agents work (#987): with `agents.keepAwake` on, the server
//! holds a sleep inhibitor while a local agent is `working` (and not silent) or a run is
//! running, releases it a short while after the last one stopped, and when the setting goes off.
//! The holder is the server, so it works with the app closed.
//!
//! The inhibitor is a helper process: `caffeinate` on macOS, `systemd-inhibit` on Linux, a
//! PowerShell that sets the execution state on Windows. It runs a command that waits on its
//! standard input, so the hold ends when the server drops the pipe (a release) and when the
//! server dies (the pipe closes): nothing is left behind.

use std::io;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use poimen_core::gui_path;
use poimen_core::keep_awake::keep_awake;
use poimen_core::settings::config_path;
use poimen_protocol::{AgentStatus, Event, TerminalStatus};

use std::sync::mpsc::Sender;

use crate::{Server, Shared, lock, now_millis};

/// How long the machine stays held after the last agent stopped working.
pub(crate) const RELEASE_AFTER: Duration = Duration::from_secs(60);
/// How often the run files are read again.
const RUNS_CHECK: Duration = Duration::from_secs(30);
/// The keep-awake state of the server.
#[derive(Default)]
pub(crate) struct KeepAwake {
    state: Mutex<Awake>,
    /// Mirror of [`Awake::held`], written under `state`: read by those that must not wait for it.
    held: AtomicBool,
}

/// What the server holds and what it decided last.
#[derive(Default)]
pub(crate) struct Awake {
    holder: Option<Child>,
    /// Since when nothing works, while held (epoch milliseconds).
    idle_since: Option<u64>,
    /// The spawn failure was logged.
    failed: bool,
    /// The program and arguments that hold, instead of the platform's (tests).
    command: Option<Vec<String>>,
    /// The last look at the run files and when it was taken.
    runs: Option<(Instant, bool)>,
}

impl Awake {
    pub(crate) fn held(&self) -> bool {
        self.holder.is_some()
    }

    fn release(&mut self) {
        if let Some(mut child) = self.holder.take() {
            // Closing the pipe ends the helper's command; the kill is for a helper that does not
            // wait on it.
            drop(child.stdin.take());
            let _ = child.kill();
            let _ = child.wait();
        }
        self.idle_since = None;
    }

    pub(crate) fn set_command(&mut self, command: Vec<String>) {
        self.command = Some(command);
    }

    /// The look at the run files taken at `at`.
    fn saw_run(&mut self, at: Instant, running: bool) {
        self.runs = Some((at, running));
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        self.release();
    }
}

/// The helper's command line for this platform; it waits until its standard input closes.
fn platform_command() -> Vec<String> {
    let words = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect();
    if cfg!(target_os = "macos") {
        words(&["caffeinate", "-i", "sh", "-c", "cat >/dev/null"])
    } else if cfg!(windows) {
        words(&[
            "powershell",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Add-Type -Name P -Namespace W -MemberDefinition '[DllImport(\"kernel32.dll\")] \
             public static extern uint SetThreadExecutionState(uint f);'; \
             [void][W.P]::SetThreadExecutionState(0x80000001); \
             [void][Console]::In.ReadToEnd()",
        ])
    } else {
        words(&[
            "systemd-inhibit",
            "--what=sleep:idle",
            "--who=poimen",
            "--why=An agent is working",
            "--mode=block",
            "sh",
            "-c",
            "cat >/dev/null",
        ])
    }
}

fn spawn(command: &[String]) -> io::Result<Child> {
    let (program, args) = command
        .split_first()
        .ok_or_else(|| io::Error::other("empty command"))?;
    let mut c = gui_path::command(program);
    c.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    c.spawn()
}

impl Shared {
    /// Whether the user config turns `agents.keepAwake` on (off without a config or when invalid).
    fn keep_awake_wanted(&self) -> bool {
        self.home
            .as_deref()
            .and_then(|home| std::fs::read_to_string(config_path(home)).ok())
            .and_then(|text| poimen_core::jsonc::from_str::<serde_json::Value>(&text).ok())
            .is_some_and(|root| keep_awake(&root).unwrap_or(false))
    }

    /// An agent of this machine works: `working`, not silent (an agent that reports nothing for a
    /// long time must not keep the machine awake for good).
    fn agent_working(&self) -> bool {
        lock(&self.inner).terminals.iter().any(|t| {
            t.info.status != TerminalStatus::Exited
                && t.info
                    .agent
                    .as_ref()
                    .is_some_and(|a| a.status == AgentStatus::Working && a.silent_since.is_none())
        })
    }

    /// A run of a followed repository is running, read from the run files at most every
    /// [`RUNS_CHECK`] (whether or not a client follows the runs).
    fn run_running(&self, awake: &mut Awake, now: Instant) -> bool {
        if let Some((at, running)) = awake.runs
            && now.duration_since(at) < RUNS_CHECK
        {
            return running;
        }
        let running = self.any_run_running();
        awake.saw_run(now, running);
        running
    }

    /// One pass at `now_ms`: takes, keeps or releases the hold.
    pub(crate) fn awake_sweep(&self, now_ms: u64) {
        let wanted = self.keep_awake_wanted();
        let mut awake = lock(&self.awake.state);
        let was = awake.held();
        if !wanted {
            awake.release();
        } else {
            let busy = self.agent_working() || self.run_running(&mut awake, Instant::now());
            if busy {
                awake.idle_since = None;
                // A helper that ended by itself is taken again.
                if let Some(child) = awake.holder.as_mut()
                    && matches!(child.try_wait(), Ok(Some(_)))
                {
                    awake.holder = None;
                }
                if awake.holder.is_none() {
                    let command = awake.command.clone().unwrap_or_else(platform_command);
                    match spawn(&command) {
                        Ok(child) => {
                            awake.holder = Some(child);
                            awake.failed = false;
                        }
                        Err(e) if !awake.failed => {
                            awake.failed = true;
                            self.log("awake", &format!("cannot hold the machine awake: {e}"));
                        }
                        Err(_) => {}
                    }
                }
            } else if awake.held() {
                let since = *awake.idle_since.get_or_insert(now_ms);
                if now_ms.saturating_sub(since) >= RELEASE_AFTER.as_millis() as u64 {
                    awake.release();
                }
            }
        }
        let now = awake.held();
        // Before the publish, so a subscription listed after it reads the new state.
        self.awake.held.store(now, Ordering::SeqCst);
        drop(awake);
        if now != was {
            self.publish(Event::ServerAwakeChanged { awake: now });
        }
    }
}

impl Server {
    /// One pass of the keep-awake check at the given time in milliseconds (#987); `serve` runs it
    /// on a timer, tests call this with a clock of their own. Take it before `serve`.
    pub fn awake_sweeper(&self) -> impl Fn(u64) + Send + Sync + 'static {
        let shared = Arc::clone(&self.shared);
        move |now_ms| shared.awake_sweep(now_ms)
    }

    /// Holds the machine awake with this command line (it must wait on its standard input)
    /// instead of the platform's; for tests.
    pub fn set_awake_command(&self, command: Vec<String>) {
        lock(&self.shared.awake.state).set_command(command);
    }
}

/// Runs [`Shared::awake_sweep`] on a timer for the life of the server.
pub(crate) fn spawn_sweeper(shared: &Arc<Shared>) {
    let shared = Arc::clone(shared);
    thread::spawn(move || {
        loop {
            thread::park_timeout(crate::hibernate::SWEEP);
            shared.awake_sweep(now_millis());
        }
    });
}

impl Shared {
    /// Tells a new subscription whether the machine is held, so a client that missed a change
    /// while its stream was down learns the current state.
    /// Only a declared client (one that knows the event) gets it.
    ///
    /// Called under the `subscribers` lock: a change stored after the read here is published once
    /// the subscriber is listed (at most twice the same state, never a missed one). Takes no
    /// lock: the order is `awake`, `inner`, `subscribers` (and `runs` before `subscribers`).
    pub(crate) fn announce_awake(&self, tx: &Sender<Event>, declared: bool) {
        if !declared {
            return;
        }
        let _ = tx.send(Event::ServerAwakeChanged {
            awake: self.awake.held.load(Ordering::SeqCst),
        });
    }
}

#[cfg(test)]
#[path = "awake_tests.rs"]
mod lock_tests;

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::runs::{Runs, Sources};
    use poimen_core::agent_events::RepoRef;
    use std::process::Command;
    use std::time::SystemTime;

    #[allow(clippy::disallowed_methods)]
    fn utc_now() -> String {
        let out = Command::new("date")
            .args(["-u", "+%Y-%m-%dT%H:%M:%SZ"])
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    fn event(seq: u32, kind: &str) -> String {
        format!(
            r#"{{"v":1,"seq":{seq},"ts":"{}","run":"r1","type":"{kind}","tone":"info"}}"#,
            utc_now()
        ) + "\n"
    }

    #[test]
    fn a_run_without_run_finished_is_running_and_a_finished_one_is_not() {
        let guard = tempfile::tempdir().unwrap();
        let shared = guard.path().to_path_buf();
        let sources = Sources {
            shared: Some(shared.clone()),
            repos: vec![RepoRef::new("/r", "/r/.git", None)],
            terminals: [("r1".to_owned(), "/r".to_owned())].into(),
        };
        let repo = |_: &str| Some(RepoRef::new("/r", "/r/.git", None));
        let running = |at: SystemTime| Runs::default().running(&sources, at, repo);
        assert!(!running(SystemTime::now()));
        let file = shared.join("r1.jsonl");
        std::fs::write(&file, event(1, "run.started")).unwrap();
        assert!(running(SystemTime::now()));
        std::fs::write(&file, event(1, "run.started") + &event(2, "run.finished")).unwrap();
        assert!(!running(SystemTime::now()));
        // Not a run file name: ignored.
        std::fs::write(shared.join("notes.txt"), event(1, "run.started")).unwrap();
        assert!(!running(SystemTime::now()));
        // A running run in a file untouched for hours is not running.
        std::fs::write(&file, event(1, "run.started")).unwrap();
        assert!(!running(SystemTime::now() + Duration::from_secs(2 * 3600)));
        // A run of another repository does not count.
        let other = r#","origin":{"repo":"o/other"}}"#;
        let line = event(1, "run.started").replace("}\n", &format!("{other}\n"));
        std::fs::write(&file, line).unwrap();
        assert!(!running(SystemTime::now()));
    }
}
