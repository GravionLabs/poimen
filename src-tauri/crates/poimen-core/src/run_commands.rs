//! Run commands of agent-events (ADR 0005 of GravionLabs/agent-events), `jsonl-file` binding: a
//! controller writes `<run>.commands/<id>.json` next to the run file, atomically (a temporary
//! name in the same directory, then rename). poimen is a controller: it never writes an event
//! file, and a command guarantees nothing until the run's events say `command.accepted`. The app writes for a run of
//! its machine, `poimen-server` for a run of its own (`run.command`, #1600).

use std::io::Write as _;
use std::path::{Path, PathBuf};

use poimen_protocol::RunCommandKind as Request;
use serde_json::{Value, json};

use crate::agent_events::run_of;

/// The `issuer` of every command poimen writes.
const ISSUER_ID: &str = "poimen";

/// The size limit of a command file in the `jsonl-file` binding; a writer may ignore a larger one.
const MAX_BYTES: usize = 16384;

/// A fresh command id: matches `^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$`, unique per call.
fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let random = std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish();
    format!("poimen-{millis:x}-{random:016x}")
}

/// The command object of `request` for `run`, at `ts` (RFC 3339).
pub fn body(request: &Request, run: &str, id: &str, ts: &str) -> Result<Value, String> {
    let mut command = json!({
        "v": 1,
        "id": id,
        "ts": ts,
        "run": run,
        "issuer": { "kind": "human", "id": ISSUER_ID },
    });
    let fields = match request {
        Request::Stop { when } => {
            if when != "after-task" && when != "now" {
                return Err(format!("unknown stop mode: {when}"));
            }
            json!({ "type": request.name(), "when": when })
        }
        Request::Answer {
            attention,
            text,
            choice,
        } => {
            if attention.is_empty() || text.trim().is_empty() {
                return Err("an answer needs an attention and a text".into());
            }
            let mut fields =
                json!({ "type": request.name(), "attention": attention, "text": text });
            if let Some(choice) = choice.as_ref().filter(|c| !c.is_empty()) {
                fields["choice"] = json!(choice);
            }
            fields
        }
    };
    if let (Some(into), Some(from)) = (command.as_object_mut(), fields.as_object()) {
        into.extend(from.clone());
    }
    Ok(command)
}

/// Writes `command` as `<dir>/<id>.json` atomically: a temporary name in the same directory,
/// then rename. A temporary name does not end in `.json`, so a writer polling the directory
/// never reads a half-written file. A command over `MAX_BYTES` is refused and writes nothing.
pub fn write_atomic(dir: &Path, id: &str, command: &Value) -> std::io::Result<PathBuf> {
    let content = format!("{command}\n");
    if content.len() > MAX_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "too long: {} bytes, a command has at most {MAX_BYTES}",
                content.len()
            ),
        ));
    }
    std::fs::create_dir_all(dir)?;
    let target = dir.join(format!("{id}.json"));
    let temp = dir.join(format!(".{id}.tmp"));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&temp, &target)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result.map(|()| target)
}

/// The directory of the commands of `run`: `<run>.commands` next to the run file `<run>.jsonl`
/// in the first of `event_dirs` that has it. A run without a file here has no directory.
pub fn commands_dir(event_dirs: &[PathBuf], run: &str) -> Option<PathBuf> {
    let file = format!("{run}.jsonl");
    // The id is the file's stem; anything else is no run file and names no path.
    run_of(Path::new(&file))?;
    event_dirs
        .iter()
        .find(|d| d.join(&file).is_file())
        .map(|d| d.join(format!("{run}.commands")))
}

/// Why a command was not written.
#[derive(Debug, PartialEq, Eq)]
pub enum SendError {
    /// The command itself is not one a run can take.
    Invalid(String),
    /// The file could not be written.
    Io(String),
}

impl std::fmt::Display for SendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::Invalid(text) | Self::Io(text)) = self;
        f.write_str(text)
    }
}

/// Writes the command of `request` for `run` into `dir` (its `<run>.commands`); returns the
/// command `id`.
pub fn write(dir: &Path, run: &str, request: &Request, ts: &str) -> Result<String, SendError> {
    let id = new_id();
    let command = body(request, run, &id, ts).map_err(SendError::Invalid)?;
    write_atomic(dir, &id, &command).map_err(|e| match e.kind() {
        std::io::ErrorKind::InvalidInput => SendError::Invalid(e.to_string()),
        _ => SendError::Io(e.to_string()),
    })?;
    Ok(id)
}

/// Writes the command of `request` for `run` next to its run file; returns the command `id`.
pub fn send(
    event_dirs: &[PathBuf],
    run: &str,
    request: &Request,
    ts: &str,
) -> Result<String, String> {
    let dir = commands_dir(event_dirs, run)
        .ok_or_else(|| format!("the run {run} has no event file on this machine"))?;
    write(&dir, run, request, ts).map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "run_commands_tests.rs"]
mod tests;
