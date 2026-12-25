//! The limits of the default Codex login (ADR 0033): Codex has no source poimen may ask without
//! its credential (ADR 0031), so they are read from the end of the session files of the agents
//! that finished a turn. No pause and no signal act on them.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use poimen_core::codex::{self, limits::Snapshot, limits::running};
use poimen_protocol::{
    AgentStatus, CODEX_AGENT, DEFAULT_ACCOUNT, LimitReading, ReportedWindow, TerminalStatus,
};

use super::{Account, State};
use crate::{Shared, lock};

/// How much of the end of a session file is read.
const TAIL_BYTES: u64 = 256 * 1024;

/// A terminal with a Codex agent that finished a turn.
struct Done {
    terminal: String,
    session: String,
    /// When the agent last reported.
    reported_at: Option<u64>,
}

/// What is remembered of the session file of a terminal.
#[derive(Default)]
pub(super) struct Seen {
    session: String,
    path: Option<PathBuf>,
    /// The report of the agent at which no file was found; the next one looks again.
    missed: Option<Option<u64>>,
    /// The size at the last read.
    size: Option<u64>,
    /// The size at the last failure that was logged.
    failed: Option<Option<u64>>,
}

/// By terminal id.
pub(super) type Files = HashMap<String, Seen>;

fn tail(path: &Path, size: u64) -> io::Result<String> {
    let mut file = File::open(path)?;
    let start = size.saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(size - start).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The newest snapshot of the session file of `done`, when its size changed.
fn read(seen: &mut Seen, done: &Done, root: &Path) -> Result<Option<Snapshot>, String> {
    if seen.session != done.session {
        *seen = Seen {
            session: done.session.clone(),
            ..Seen::default()
        };
    }
    if seen.path.is_none() {
        if seen.missed == Some(done.reported_at) {
            return Ok(None);
        }
        seen.path = codex::locate(root, &done.session);
        seen.missed = seen.path.is_none().then_some(done.reported_at);
    }
    let Some(path) = seen.path.clone() else {
        return Ok(None);
    };
    let mut size = None;
    let text = std::fs::metadata(&path).and_then(|meta| {
        if !meta.is_file() {
            return Err(io::Error::other("not a file"));
        }
        size = Some(meta.len());
        if seen.size == size {
            return Ok(None);
        }
        tail(&path, meta.len()).map(Some)
    });
    match text {
        Ok(None) => Ok(None),
        Ok(Some(text)) => {
            seen.size = size;
            seen.failed = None;
            Ok(codex::limits::newest(&text))
        }
        Err(e) => {
            if e.kind() == io::ErrorKind::NotFound {
                seen.path = None;
            }
            if seen.failed == Some(size) {
                return Ok(None);
            }
            seen.failed = Some(size);
            Err(format!("cannot read {}: {e}", path.display()))
        }
    }
}

impl State {
    /// Takes the snapshots read and drops the windows that reset by `now`; true when a reading
    /// appeared, changed or was dropped.
    fn codex(&mut self, snapshots: Vec<Snapshot>, now: u64) -> bool {
        let account: Account = (CODEX_AGENT, DEFAULT_ACCOUNT.to_owned());
        let mut changed = false;
        for snapshot in snapshots {
            let windows: Vec<ReportedWindow> = snapshot
                .windows
                .into_iter()
                .filter(|w| running(w.resets_at.as_deref(), now))
                .collect();
            // A read time ahead of the clock would keep every later reading out.
            changed |= self.report(&account, &windows, snapshot.read_at.min(now));
        }
        if let Some(entry) = self.accounts.get_mut(&account) {
            let before = entry.readings.len();
            entry
                .readings
                .retain(|r: &LimitReading| running(r.resets_at.as_deref(), now));
            changed |= entry.readings.len() != before;
            if entry.readings.is_empty() {
                self.accounts.remove(&account);
            }
        }
        changed
    }
}

impl Shared {
    /// Reads the session files of the finished Codex agents that grew or shrank; true when a
    /// reading of Codex changed. The files are read without the lock of the terminals or of the
    /// readings.
    pub(super) fn codex_sweep(&self, home: &Path) -> bool {
        let mut seen = lock(&self.limits.codex);
        let (ids, done) = {
            let inner = lock(&self.inner);
            let ids: HashSet<String> = inner.terminals.iter().map(|t| t.info.id.clone()).collect();
            let done: Vec<Done> = inner
                .terminals
                .iter()
                .map(|t| &t.info)
                .filter(|t| t.status == TerminalStatus::Running && t.hibernated.is_none())
                .filter_map(|t| {
                    let agent = t.agent.as_ref()?;
                    let codex = agent.agent.as_deref() == Some(CODEX_AGENT);
                    (codex && agent.status == AgentStatus::Done).then_some(())?;
                    Some(Done {
                        terminal: t.id.clone(),
                        session: agent.session_id.clone()?,
                        reported_at: agent.reported_at,
                    })
                })
                .collect();
            (ids, done)
        };
        seen.retain(|id, _| ids.contains(id));
        let root = codex::sessions_root(home);
        let mut snapshots = Vec::new();
        for done in done {
            let entry = seen.entry(done.terminal.clone()).or_default();
            match read(entry, &done, &root) {
                Ok(found) => snapshots.extend(found),
                Err(why) => self.log("limits", &why),
            }
        }
        lock(&self.limits.state).codex(snapshots, self.clock_ms())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(reported_at: u64) -> Done {
        Done {
            terminal: "t1".into(),
            session: "019b5c2e-7a10-7c43-9d1e-5f0a6b7c8d90".into(),
            reported_at: Some(reported_at),
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_is_an_error_once_per_size() {
        // A directory where the file was: its metadata is there, reading it is not possible.
        let dir = tempfile::tempdir().unwrap();
        let mut seen = Seen {
            session: done(1).session,
            path: Some(dir.path().to_path_buf()),
            ..Seen::default()
        };
        let first = read(&mut seen, &done(1), Path::new("/nowhere"));
        let second = read(&mut seen, &done(1), Path::new("/nowhere"));
        assert!(first.is_err(), "{first:?}");
        assert_eq!(second, Ok(None));
    }

    #[test]
    fn the_newest_snapshot_of_a_large_file_is_read_from_its_end() {
        let snapshot = |second: u32, percent: f64| {
            format!(
                r#"{{"timestamp":"2026-12-24T08:00:{second:02}Z","type":"event_msg","payload":{{"type":"token_count","rate_limits":{{"primary":{{"used_percent":{percent},"window_minutes":300}}}}}}}}"#
            ) + "\n"
        };
        let other = format!("{{\"type\":\"other\",\"text\":\"{}\"}}\n", "x".repeat(1000));
        let filler = other.repeat(TAIL_BYTES as usize / other.len() + 1);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rollout.jsonl");
        std::fs::write(&path, snapshot(1, 10.0) + &filler + &snapshot(2, 90.0)).unwrap();
        let mut seen = Seen {
            session: done(1).session,
            path: Some(path),
            ..Seen::default()
        };
        let found = read(&mut seen, &done(1), Path::new("/nowhere"))
            .unwrap()
            .unwrap();
        assert_eq!(found.windows[0].utilization, 0.9);
    }

    #[test]
    fn a_session_without_a_file_is_looked_for_again_after_the_next_report() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let day = root.join("2026/12/24");
        let mut seen = Seen::default();
        assert_eq!(read(&mut seen, &done(1), root), Ok(None));
        std::fs::create_dir_all(&day).unwrap();
        let name = format!("rollout-2026-12-24T09-15-02-{}.jsonl", done(1).session);
        std::fs::write(day.join(name), "{}\n").unwrap();
        read(&mut seen, &done(1), root).unwrap();
        assert!(seen.path.is_none(), "not on every sweep");
        read(&mut seen, &done(2), root).unwrap();
        assert!(seen.path.is_some());
        assert_eq!(seen.size, Some(3));
    }
}
