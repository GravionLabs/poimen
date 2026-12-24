//! The hosts a sandboxed process was refused (#2165). The sandbox engine appends them to a file
//! outside the sandbox; [`DenialFeed`] reads it and writes a run of its own in the shared event
//! directory (agent-events `jsonl-file`), with one `sandbox.denied` per host and port. The same run
//! reports a file poimen removed from a repository after the process.
//!
//! A sandboxed process can write that directory, so the run file is created new (never through a
//! link it put there) and stays open. It can also have any host refused as often as it likes, so
//! what is read of the engine's file is bounded per turn, per line and in all.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use poimen_core::agent_events::RepoRef;
use poimen_core::{git, notify};
use poimen_protocol::files::utc_now;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The page every denial links to.
pub(super) const GUIDE: &str = "https://gravionlabs.github.io/poimen/guide/sandbox/#your-own-hosts";

/// A process that tries ever new hosts fills the file no further.
const MAX_HOSTS: usize = 200;
/// Read of the engine's file per turn, and in all.
const MAX_TURN: usize = 16 * 1024;
const MAX_READ: u64 = 256 * 1024;
/// A longer line is no denial.
const MAX_LINE: usize = 512;

/// What a [`DenialFeed`] needs, also to go on after a server restart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DenialSpec {
    /// The profile's name.
    pub profile: String,
    pub cwd: PathBuf,
    /// Names the run of the denials.
    pub title: String,
    pub events_dir: Option<PathBuf>,
    /// The engine's file.
    pub file: PathBuf,
    /// The bytes of it already read.
    #[serde(default)]
    pub read: u64,
    /// The files that are removed at the end when the process added them ([`super::Wrapped`]).
    #[serde(default)]
    pub added: Vec<PathBuf>,
}

#[derive(Deserialize)]
struct Line {
    denied: String,
    port: u16,
}

/// The denials of one process: the engine's file and the run they become.
pub(crate) struct DenialFeed {
    pub(crate) spec: DenialSpec,
    log: DenialLog,
    /// The rest of a line longer than [`MAX_LINE`] is passed over.
    skipping: bool,
}

impl DenialFeed {
    pub(crate) fn new(spec: DenialSpec, terminal_id: &str) -> Self {
        let log = DenialLog::new(
            spec.events_dir.clone(),
            spec.cwd.clone(),
            spec.title.clone(),
            spec.profile.clone(),
            terminal_id.to_owned(),
        );
        Self {
            spec,
            log,
            skipping: false,
        }
    }

    /// Reads what the file gained, at most [`MAX_TURN`] bytes; whether anything was read.
    pub(crate) fn poll(&mut self) -> bool {
        let left = MAX_READ.saturating_sub(self.spec.read);
        if left == 0 || self.log.seen.len() >= MAX_HOSTS {
            return false;
        }
        let mut chunk = Vec::new();
        let read = File::open(&self.spec.file).and_then(|mut file| {
            file.seek(SeekFrom::Start(self.spec.read))?;
            file.take(left.min(MAX_TURN as u64)).read_to_end(&mut chunk)
        });
        if read.is_err() {
            // Nothing was refused yet.
            return false;
        }
        // Whole lines only; a chunk that is all one line is too long for a denial.
        let end = match chunk.iter().rposition(|b| *b == b'\n') {
            Some(last) => last + 1,
            None if chunk.len() > MAX_LINE => chunk.len(),
            None => return false,
        };
        for line in chunk[..end].split_inclusive(|b| *b == b'\n') {
            let whole = line.ends_with(b"\n");
            let skipped = std::mem::replace(&mut self.skipping, !whole);
            if whole && !skipped && line.len() <= MAX_LINE {
                self.line(line);
            }
        }
        self.spec.read += end as u64;
        true
    }

    fn line(&mut self, line: &[u8]) {
        let Ok(Line { denied, port }) = serde_json::from_slice(line) else {
            return;
        };
        let Some(host) = recordable(&denied) else {
            return;
        };
        if let Err(e) = self.log.denied(&host, port) {
            eprintln!("poimen-server: the denied host {host} was not recorded: {e}");
        }
    }

    /// Reports `files`, which a sandboxed process had added to a repository and poimen removed: an
    /// event of the run and a line on stderr, which `sandbox-run` shows in its terminal.
    pub(crate) fn removed(&mut self, files: &[PathBuf]) {
        for file in files {
            let text = removed_text(file);
            eprintln!("poimen: {text}");
            if let Err(e) = self.log.removed(&text) {
                eprintln!("poimen: no event of it was written: {e}");
            }
        }
    }

    /// The process ended: what is left is read, what it added is removed, the run finishes and
    /// the file goes.
    pub(crate) fn finish(mut self) {
        while self.poll() {}
        let mut added = std::mem::take(&mut self.spec.added);
        added.retain(|file| std::fs::remove_file(file).is_ok());
        self.removed(&added);
        self.log.finish();
        let _ = std::fs::remove_file(&self.spec.file);
    }
}

/// What the user reads about a removed file.
pub(crate) fn removed_text(file: &Path) -> String {
    format!(
        "removed {}, which a sandboxed process had added to the repository",
        file.display()
    )
}

/// A refused host as it is recorded. Unlike an entry of `sandbox.hosts` it may be anything a
/// request can name: an address, `localhost`, a dotless name.
fn recordable(host: &str) -> Option<String> {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let name = host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b".-_:".contains(&b));
    (name && !host.is_empty() && host.len() <= 253).then_some(host)
}

pub(super) struct DenialLog {
    dir: Option<PathBuf>,
    cwd: PathBuf,
    title: String,
    profile: String,
    /// The terminal of the process, which the Flow tab of its pane looks for. Not
    /// `poimen.terminal`: that would make this the run of the pane.
    terminal: String,
    run: String,
    seq: u64,
    file: Option<File>,
    seen: HashSet<(String, u16)>,
}

impl DenialLog {
    fn new(
        dir: Option<PathBuf>,
        cwd: PathBuf,
        title: String,
        profile: String,
        terminal: String,
    ) -> Self {
        Self {
            dir,
            cwd,
            title,
            profile,
            terminal,
            run: String::new(),
            seq: 0,
            file: None,
            seen: HashSet::new(),
        }
    }

    /// Writes the denial of `host`:`port`, once per run.
    fn denied(&mut self, host: &str, port: u16) -> io::Result<()> {
        if self.seen.len() >= MAX_HOSTS || !self.seen.insert((host.to_owned(), port)) {
            return Ok(());
        }
        if self.file.is_none() {
            self.start()?;
        }
        let text = format!("{host}:{port} refused by sandbox profile {}", self.profile);
        self.write(json!({
            "type": "sandbox.denied",
            "tone": "warning",
            "text": text,
            "sandbox": {"host": host, "port": port, "profile": self.profile},
            "links": [{"rel": "guide", "url": GUIDE, "title": "Sandbox guide"}],
        }))
    }

    fn removed(&mut self, text: &str) -> io::Result<()> {
        if self.file.is_none() {
            self.start()?;
        }
        self.write(json!({"type": "progress", "tone": "warning", "text": text}))
    }

    /// Ends the run, when one was started.
    fn finish(&mut self) {
        if self.file.is_some() {
            let _ = self.write(json!({
                "type": "run.finished", "tone": "neutral", "outcome": "succeeded",
            }));
            self.file = None;
        }
    }

    fn start(&mut self) -> io::Result<()> {
        let dir = self
            .dir
            .as_deref()
            .ok_or_else(|| io::Error::other("no event directory"))?;
        std::fs::create_dir_all(dir)?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        self.run = format!("sandbox-{nanos}-{}", std::process::id());
        let path = dir.join(format!("{}.jsonl", self.run));
        self.file = Some(File::options().write(true).create_new(true).open(path)?);
        let cwd = self.cwd.to_string_lossy();
        let mut origin = json!({});
        if let Some(repo) = RepoRef::of(&cwd) {
            origin["repo"] = json!(repo.name);
            origin["worktree"] = json!(repo.top);
        }
        let head = git::run_bytes(&cwd, &["symbolic-ref", "--quiet", "--short", "HEAD"]);
        if let Ok(head) = head {
            origin["branch"] = json!(String::from_utf8_lossy(&head).trim());
        }
        let machine = notify::machine_name();
        if !machine.is_empty() {
            origin["host"] = json!(machine);
        }
        let title = format!("Sandbox: {}", self.title);
        self.write(json!({
            "type": "run.started",
            "tone": "neutral",
            "profiles": ["sandbox@1"],
            "host": {
                "jsonl-file.pid": std::process::id().to_string(),
                "poimen.sandbox": self.terminal,
            },
            "origin": origin,
            "subject": {"kind": "sandbox", "id": self.run, "title": title},
        }))
    }

    fn write(&mut self, mut event: Value) -> io::Result<()> {
        let Some(file) = self.file.as_mut() else {
            return Ok(());
        };
        self.seq += 1;
        event["v"] = json!(1);
        event["seq"] = json!(self.seq);
        event["ts"] = json!(utc_now());
        event["run"] = json!(self.run);
        file.write_all(format!("{event}\n").as_bytes())
    }
}

/// How often a [`Follower`] reads.
const FOLLOW: Duration = Duration::from_millis(500);

/// Reads the denials of one process on a thread of its own, for a process the server did not
/// start itself (`sandbox-run`); dropping it reads what is left and finishes the run.
pub struct Follower(Option<(Sender<()>, JoinHandle<()>)>);

/// `removed` are the files removed before the start.
pub fn follow(spec: DenialSpec, terminal_id: &str, removed: &[PathBuf]) -> Follower {
    let mut feed = DenialFeed::new(spec, terminal_id);
    feed.removed(removed);
    let (stop, stopped) = mpsc::channel::<()>();
    let thread = thread::spawn(move || {
        while stopped.recv_timeout(FOLLOW) == Err(RecvTimeoutError::Timeout) {
            feed.poll();
        }
        feed.finish();
    });
    Follower(Some((stop, thread)))
}

impl Drop for Follower {
    fn drop(&mut self) {
        if let Some((stop, thread)) = self.0.take() {
            drop(stop);
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
#[path = "denials_tests.rs"]
mod tests;
