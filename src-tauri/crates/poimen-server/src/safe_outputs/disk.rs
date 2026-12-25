//! The previews of triggered runs on disk (#2217): one versioned file per run, so a damaged file
//! costs one preview. Whatever cannot be read exactly as this version wrote it is lost: it has no
//! items, so nothing of it can be applied. The file of a newer version is kept for that version.
//! The check against the declaration is not tamper-proof, as both are in the file: the file
//! permissions are the boundary.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use poimen_protocol::{SafeOutputAdd, SafeOutputItem, SafeOutputKind, SafeOutputRun};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{Entry, MAX_DIFF, MAX_RUNS, check};
use crate::store::{create_private_dir, sync_dir, write_private};

/// The format of a file; another one is lost, not guessed.
pub(super) const VERSION: u32 = 1;

/// The largest file written or read.
pub(super) const MAX_FILE: usize = 16 * MAX_DIFF;

#[derive(Serialize)]
struct Written<'a> {
    version: u32,
    created_ms: u64,
    saved_ms: u64,
    run: &'a SafeOutputRun,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    version: u32,
    created_ms: u64,
    saved_ms: u64,
    run: Value,
}

/// Why a file was not read.
enum Unread {
    /// A newer version wrote it.
    Newer(u64),
    Damaged(String),
}

impl From<String> for Unread {
    fn from(reason: String) -> Self {
        Self::Damaged(reason)
    }
}

/// The format of the file, whatever else it holds; of one too large to parse, only when it is in
/// front, where this version writes it.
fn version(data: &[u8]) -> Option<u64> {
    #[derive(Deserialize)]
    struct Head {
        version: u64,
    }
    if data.len() <= MAX_FILE {
        return serde_json::from_slice::<Head>(data).ok().map(|h| h.version);
    }
    let digits = data.strip_prefix(br#"{"version":"#)?;
    let end = digits.iter().position(|b| !b.is_ascii_digit())?;
    std::str::from_utf8(&digits[..end]).ok()?.parse().ok()
}

/// Whether every item is one that [`check`] makes of the declaration of the run.
fn as_declared(run: &SafeOutputRun) -> bool {
    let mut before = run.clone();
    before.items.clear();
    run.items.iter().all(|item| {
        let open = SafeOutputItem {
            done: false,
            ..item.clone()
        };
        let same = recheck(&before, item) == Some(open);
        before.items.push(item.clone());
        same
    })
}

/// The item [`check`] makes of the call that would have led to `item`.
fn recheck(run: &SafeOutputRun, item: &SafeOutputItem) -> Option<SafeOutputItem> {
    let declared = run.declared.iter().find(|d| d.kind == item.kind)?;
    let mut arguments = Map::new();
    let mut given = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            arguments.insert(key.to_owned(), value);
        }
    };
    given("title", item.title.as_ref().map(|t| json!(t)));
    given("body", item.body.as_ref().map(|b| json!(b)));
    given("branch", item.branch.as_ref().map(|b| json!(b)));
    given("item_number", item.number.map(|n| json!(n)));
    // `check` puts the declared labels in front only where it creates.
    let creates = matches!(
        item.kind,
        SafeOutputKind::CreateIssue | SafeOutputKind::CreatePullRequest
    );
    let labels: Vec<_> = item
        .labels
        .iter()
        .filter(|l| !(creates && declared.labels.contains(l)))
        .collect();
    given("labels", Some(json!(labels)));
    let add = SafeOutputAdd {
        run: run.run.clone(),
        tool: item.kind.tool().to_owned(),
        arguments: Value::Object(arguments),
        diff: item.diff.clone(),
    };
    check(run, &add).ok()
}

/// The file of a run; `None` for an id that is no plain file name.
fn file(dir: &Path, run: &str) -> Option<PathBuf> {
    let plain = !run.is_empty()
        && run.len() <= 200
        && !run.starts_with('.')
        && run
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    plain.then(|| dir.join(format!("{run}.json")))
}

/// Replaces the file of the entry, synced, so what was applied stays applied after a power loss.
pub(super) fn write(dir: &Path, entry: &Entry, now: u64) -> io::Result<()> {
    let path =
        file(dir, &entry.run.run).ok_or_else(|| io::Error::other("the run id is no file name"))?;
    let data = serde_json::to_vec(&Written {
        version: VERSION,
        created_ms: entry.created_ms,
        saved_ms: now,
        run: &entry.run,
    })
    .map_err(io::Error::other)?;
    if data.len() > MAX_FILE {
        return Err(io::Error::other("the preview is too large to keep"));
    }
    let _writing = crate::sealed::writing(&path)?;
    if !dir.is_dir() {
        create_private_dir(dir)?;
        sync_dir(dir.parent());
    }
    let tmp = path.with_extension("tmp");
    write_private(&tmp, &data)?;
    fs::rename(&tmp, &path)?;
    sync_dir(Some(dir));
    Ok(())
}

pub(super) fn remove(dir: &Path, run: &str) -> io::Result<()> {
    let Some(path) = file(dir, run) else {
        return Ok(());
    };
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => {
            sync_dir(Some(dir));
            Ok(())
        }
    }
}

fn read(path: &Path, id: &str) -> Result<Entry, Unread> {
    let mut data = Vec::new();
    let regular = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !regular.is_file() {
        return Err("not a regular file".to_owned().into());
    }
    fs::File::open(path)
        .and_then(|f| f.take(MAX_FILE as u64 + 1).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    if let Some(newer) = version(&data).filter(|v| *v > u64::from(VERSION)) {
        return Err(Unread::Newer(newer));
    }
    if data.len() > MAX_FILE {
        return Err("too large".to_owned().into());
    }
    let stored: Stored = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    if stored.version != VERSION {
        return Err(format!("unknown format {}", stored.version).into());
    }
    let run: SafeOutputRun =
        serde_json::from_value(stored.run.clone()).map_err(|e| e.to_string())?;
    // A field this version does not know would be dropped, and might have narrowed the preview.
    if serde_json::to_value(&run).map_err(|e| e.to_string())? != stored.run {
        return Err("fields of an unknown format".to_owned().into());
    }
    let items_fit =
        run.items.iter().zip(1..).all(|(item, id)| {
            item.id == id && item.diff.as_ref().is_none_or(|d| d.len() <= MAX_DIFF)
        });
    // A later time would put off the expiry.
    let late = |ms: u64| ms > stored.saved_ms;
    if run.run != id
        || !run.triggered
        || run.lost
        || !items_fit
        || late(stored.created_ms)
        || run.ended_ms.is_some_and(late)
        || !as_declared(&run)
    {
        return Err("inconsistent content".to_owned().into());
    }
    Ok(Entry {
        run,
        created_ms: stored.created_ms,
        saved_ms: stored.saved_ms,
        newer: false,
    })
}

/// The entry of a preview that could not be read; it ages from the file's last change.
fn lost(path: &Path, id: &str) -> Entry {
    let changed = fs::symlink_metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    Entry {
        run: SafeOutputRun {
            run: id.to_owned(),
            terminal_id: None,
            workflow: String::new(),
            repository: None,
            number: None,
            declared: Vec::new(),
            unsupported: Vec::new(),
            items: Vec::new(),
            dir: None,
            triggered: true,
            ended_ms: None,
            expired: false,
            lost: true,
        },
        created_ms: changed,
        saved_ms: changed,
        newer: false,
    }
}

/// The newest [`MAX_RUNS`] previews of `dir`, oldest first, and what to log. Older files, but none
/// of a newer version, and leftovers of a broken write are removed.
pub(super) fn load(dir: &Path) -> (Vec<Entry>, Vec<String>) {
    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    let listed = match fs::read_dir(dir) {
        Ok(listed) => listed,
        Err(e) => {
            if e.kind() != io::ErrorKind::NotFound {
                warnings.push(format!("{} cannot be read: {e}", dir.display()));
            }
            return (entries, warnings);
        }
    };
    for found in listed.flatten() {
        let path = found.path();
        let extension = path.extension().and_then(|e| e.to_str());
        if extension == Some("tmp") {
            let _ = fs::remove_file(&path);
            continue;
        }
        let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if extension != Some("json") || file(dir, id).is_none() {
            continue;
        }
        entries.push(read(&path, id).unwrap_or_else(|unread| {
            let (reason, newer) = match unread {
                Unread::Newer(v) => (format!("kept for the newer format {v}"), true),
                Unread::Damaged(reason) => (reason, false),
            };
            warnings.push(format!("the preview {} is lost: {reason}", path.display()));
            Entry {
                newer,
                ..lost(&path, id)
            }
        }));
    }
    entries.sort_by(|a, b| (a.created_ms, &a.run.run).cmp(&(b.created_ms, &b.run.run)));
    let over = entries.len().saturating_sub(MAX_RUNS);
    for old in entries.drain(..over).filter(|old| !old.newer) {
        if let Err(e) = remove(dir, &old.run.run) {
            warnings.push(format!("the preview {} stays on disk: {e}", old.run.run));
        }
    }
    (entries, warnings)
}

#[cfg(test)]
#[path = "disk_tests.rs"]
mod tests;
