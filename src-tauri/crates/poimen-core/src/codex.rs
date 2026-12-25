//! The session files of Codex CLI: where they are and what is read from them. A session is one
//! `<CODEX_HOME>/sessions/YYYY/MM/DD/rollout-<local time>-<thread id>.jsonl` (`CODEX_HOME` other
//! than `~/.codex` is not read), written with the first turn; a rolled back thread has
//! `..-<thread id>_<rollout id>.jsonl`. Reads only; the files are Codex's own.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::transcripts::is_safe_session_id;

pub mod limits;
mod transcript;
pub use transcript::{Tracker, watch_usage, watch_with};

/// Length of the `YYYY-MM-DDTHH-MM-SS` of a file name.
const TIME_CHARS: usize = 19;
/// Lines read looking for the `session_meta`.
const META_LINES: usize = 5;
/// Codex puts context before the typed prompt and ends it with this.
const REQUEST_MARKER: &str = "## My request for Codex:";

/// What the `session_meta` line says about a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta {
    /// The thread id `codex resume` takes.
    pub id: String,
    /// The directory the session was started in.
    pub cwd: String,
    /// ISO 8601 time the session started.
    pub timestamp: String,
    /// `cli`, `vscode`, `exec`, `mcp`; `None` for a subagent (an object) or when absent.
    pub source: Option<String>,
    /// Which shape the lines of the conversation have (`history_mode`).
    pub paginated: bool,
}

/// `<home>/.codex/sessions`.
pub fn sessions_root(home: &Path) -> PathBuf {
    home.join(".codex").join("sessions")
}

/// The entries of `dir` whose name `keep` accepts, names descending (they sort by time).
fn newest_first(dir: &Path, keep: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(&keep))
        .map(|e| e.path())
        .collect();
    out.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    out
}

/// The `rollout-*.jsonl` files of the `YYYY/MM/DD` folders below `root`, newest first. A folder
/// is listed only when the iteration reaches it.
pub fn session_files(root: &Path) -> impl Iterator<Item = PathBuf> {
    fn digits(len: usize) -> impl Fn(&str) -> bool {
        move |name| name.len() == len && name.bytes().all(|b| b.is_ascii_digit())
    }
    newest_first(root, digits(4))
        .into_iter()
        .flat_map(|year| newest_first(&year, digits(2)))
        .flat_map(|month| newest_first(&month, digits(2)))
        .flat_map(|day| {
            newest_first(&day, |name| {
                name.starts_with("rollout-") && name.ends_with(".jsonl")
            })
        })
}

/// The thread id in the name of a session file; `None` for another name or an unsafe id.
pub fn session_id_of(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let rest = name.strip_prefix("rollout-")?.strip_suffix(".jsonl")?;
    let id = rest.get(TIME_CHARS..)?.strip_prefix('-')?;
    let id = id.split('_').next()?;
    is_safe_session_id(id).then(|| id.to_owned())
}

/// The newest file of the thread `session` below `root`.
pub fn locate(root: &Path, session: &str) -> Option<PathBuf> {
    session_files(root).find(|p| session_id_of(p).as_deref() == Some(session))
}

/// The `session_meta` among the first lines of a session file.
pub fn read_meta(path: &Path) -> Option<Meta> {
    let lines = BufReader::new(File::open(path).ok()?).lines();
    let mut meta = lines
        .take(META_LINES)
        .map_while(Result::ok)
        .filter_map(|l| serde_json::from_str::<Value>(&l).ok())
        .find(|v| v.get("type").and_then(Value::as_str) == Some("session_meta"))?;
    let payload = meta.get_mut("payload")?.take();
    let text = |key: &str| payload.get(key).and_then(Value::as_str).map(str::to_owned);
    Some(Meta {
        id: text("id")?,
        cwd: text("cwd")?,
        timestamp: text("timestamp")?,
        source: text("source"),
        paginated: text("history_mode").as_deref() == Some("paginated"),
    })
}

/// The prompt of the user a parsed line holds, without the context Codex put before it; `None`
/// for any other line and for a prompt without text. A paginated history records it as a
/// completed `UserMessage` item, a legacy one as a `user_message` event.
pub fn user_text(line: &Value, paginated: bool) -> Option<String> {
    if line.get("type")?.as_str()? != "event_msg" {
        return None;
    }
    let payload = line.get("payload")?;
    let kind = payload.get("type")?.as_str()?;
    let text = if paginated {
        let item = payload.get("item")?;
        if kind != "item_completed" || item.get("type")?.as_str()? != "UserMessage" {
            return None;
        }
        item.get("content")?
            .as_array()?
            .iter()
            .filter(|c| c.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|c| c.get("text")?.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        if kind != "user_message" {
            return None;
        }
        payload.get("message")?.as_str()?.to_owned()
    };
    let typed = text
        .split_once(REQUEST_MARKER)
        .map_or(text.as_str(), |(_, after)| after)
        .trim();
    (!typed.is_empty()).then(|| typed.to_owned())
}

#[cfg(test)]
mod tests;
