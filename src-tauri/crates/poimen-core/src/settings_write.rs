//! The only writer of `config.json`: locks out other writers, follows a symlink and replaces the
//! file in one step.

use std::ffi::OsString;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::{config_dir, config_path};

/// How long a save waits for another writer; an edit takes milliseconds.
const LOCK_DEADLINE: Duration = Duration::from_secs(5);
const LOCK_RETRY: Duration = Duration::from_millis(5);

/// Reads `config.json` under `home`, applies `edit` to its text and writes the result through a
/// temporary file. Every writer of the file (the app and the server) goes through here: a lock
/// covers the read, the edit and the write, and `edit` changes one key, so keys and comments it
/// does not touch stay. A symlinked `config.json` stays a link and its target is written.
/// `edit` must not save itself: it runs while the lock is held.
pub fn save_with(home: &Path, edit: impl Fn(&str) -> Result<String, String>) -> Result<(), String> {
    save_within(home, LOCK_DEADLINE, edit)
}

/// [`save_with`] that waits at most `deadline` for another writer.
pub(super) fn save_within(
    home: &Path,
    deadline: Duration,
    edit: impl Fn(&str) -> Result<String, String>,
) -> Result<(), String> {
    std::fs::create_dir_all(config_dir(home)).map_err(|e| e.to_string())?;
    // Held until the function returns.
    let _lock = lock(&config_dir(home).join("config.json.lock"), deadline)?;
    let target = resolve(&config_path(home))?;
    let next = match std::fs::read_to_string(&target) {
        Ok(text) => {
            let next = edit(&text)?;
            if next == text {
                return Ok(());
            }
            next
        }
        Err(e) if e.kind() == ErrorKind::NotFound => edit("{}").map(|t| t + "\n")?,
        Err(e) => return Err(format!("cannot read config.json: {e}")),
    };
    replace(&target, &next).map_err(|e| format!("cannot write {}: {e}", target.display()))
}

/// Takes the lock file at `path`, creating it. The file stays: removing it would let two writers
/// lock two different files. Closing the handle, also by a crash, frees the lock.
fn lock(path: &Path, deadline: Duration) -> Result<File, String> {
    let failed = |e: std::io::Error| format!("cannot lock {}: {e}", path.display());
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .map_err(failed)?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if start.elapsed() < deadline => {
                std::thread::sleep(LOCK_RETRY);
            }
            Err(TryLockError::WouldBlock) => {
                return Err(format!(
                    "config.json was not changed: another process holds {}",
                    path.display()
                ));
            }
            Err(TryLockError::Error(e)) => return Err(failed(e)),
        }
    }
}

/// The file behind `path` when it is a symlink, else `path` itself (which may not exist yet).
fn resolve(path: &Path) -> Result<PathBuf, String> {
    if !path.is_symlink() {
        return Ok(path.to_path_buf());
    }
    path.canonicalize().map_err(|e| {
        let to = std::fs::read_link(path).unwrap_or_default();
        format!(
            "{} is a link to {}, which cannot be opened: {e}",
            path.display(),
            to.display()
        )
    })
}

/// Replaces `target` by a file with `text`: a synced temporary file beside it (a rename works only
/// within one file system), then a rename.
fn replace(target: &Path, text: &str) -> std::io::Result<()> {
    static NEXT_TMP: AtomicU64 = AtomicU64::new(0);
    let n = NEXT_TMP.fetch_add(1, Ordering::Relaxed);
    let mut name = target.file_name().map(OsString::from).unwrap_or_default();
    name.push(format!(".{}-{n}.tmp", std::process::id()));
    let tmp = target.with_file_name(name);
    let written = File::create(&tmp)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&tmp, target));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}
