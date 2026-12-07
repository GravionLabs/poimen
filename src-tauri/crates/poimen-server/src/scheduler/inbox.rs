//! The `inbox/` of a bot home (#1843, ADR 0036): one JSON file per GitHub event.

use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// At most this many event files are kept; the oldest go first.
const MAX_FILES: usize = 50;

/// Writes the files `(name, content)`, oldest first, to `inbox/` of the bot home `root`. `Err` says
/// why nothing or not everything was written.
pub(super) fn write(root: &Path, files: &[(String, String)]) -> Result<(), String> {
    let dir = checked(root)?;
    let files = &files[files.len().saturating_sub(MAX_FILES)..];
    put(&dir, files).map_err(|e| format!("inbox cannot be written: {e}"))
}

/// The real directory `inbox` right below `root`, created when there is none.
fn checked(root: &Path) -> Result<PathBuf, String> {
    let failed = |e: io::Error| format!("inbox cannot be written: {e}");
    let real = root.canonicalize().map_err(failed)?;
    let dir = real.join("inbox");
    match fs::symlink_metadata(&dir) {
        Ok(meta) if meta.is_dir() && dir.canonicalize().map_err(failed)? == dir => Ok(dir),
        Ok(_) => Err("inbox is not a directory of the bot home".into()),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            fs::create_dir(&dir).map_err(failed)?;
            Ok(dir)
        }
        Err(e) => Err(failed(e)),
    }
}

fn put(dir: &Path, files: &[(String, String)]) -> io::Result<()> {
    let mut old: Vec<(SystemTime, String)> = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let meta = entry.metadata()?;
        // A file of the user or the bot is none of ours.
        let ours = meta.is_file()
            && name.ends_with(".json")
            && (name.starts_with("ci_failed-") || name.starts_with("issue_labeled-"));
        if ours && !files.iter().any(|(n, _)| *n == name) {
            old.push((meta.modified()?, name));
        }
    }
    old.sort();
    let over = (old.len() + files.len()).saturating_sub(MAX_FILES);
    for (_, name) in &old[..over.min(old.len())] {
        fs::remove_file(dir.join(name))?;
    }
    for (name, content) in files {
        // A rename replaces a link of that name and does not follow it.
        let tmp = dir.join(".event.tmp");
        match fs::remove_file(&tmp) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        fs::File::create_new(&tmp)?.write_all(content.as_bytes())?;
        fs::rename(&tmp, dir.join(name))?;
    }
    Ok(())
}
