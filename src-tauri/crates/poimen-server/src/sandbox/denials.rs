//! The run file of the hosts a sandboxed process was refused (#2165): a run of its own, written by
//! the server in the shared event directory (agent-events `jsonl-file`), with one `sandbox.denied`
//! per host and port.
//!
//! A sandboxed process can write that directory, so the file is created new (never through a
//! link it put there) and stays open.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use poimen_core::agent_events::RepoRef;
use poimen_core::{git, notify};
use poimen_protocol::files::utc_now;
use serde_json::{Value, json};

/// The page every denial links to.
pub(super) const GUIDE: &str = "https://gravionlabs.github.io/poimen/guide/sandbox/#your-own-hosts";

/// A process that tries ever new hosts fills the file no further.
const MAX_HOSTS: usize = 200;

pub(super) struct DenialLog {
    dir: Option<PathBuf>,
    cwd: PathBuf,
    title: String,
    profile: String,
    /// The terminal of the process, which the Flow tab of its pane looks for. Not
    /// `poimen.terminal`: that would make this the run of the pane.
    pub(super) terminal: String,
    run: String,
    seq: u64,
    file: Option<File>,
    seen: HashSet<(String, u16)>,
}

impl DenialLog {
    pub(super) fn new(dir: Option<PathBuf>, cwd: PathBuf, title: String, profile: String) -> Self {
        Self {
            dir,
            cwd,
            title,
            profile,
            terminal: String::new(),
            run: String::new(),
            seq: 0,
            file: None,
            seen: HashSet::new(),
        }
    }

    /// Writes the denial of `host`:`port`, once per run.
    pub(super) fn denied(&mut self, host: &str, port: u16) -> io::Result<()> {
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

    /// Ends the run, when one was started.
    pub(super) fn finish(&mut self) {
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
