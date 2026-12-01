//! Saving a text file of the preview tab (#1337, ADR 0024): only inside the directory of an open
//! space, only over the version the buffer was loaded from, atomically, and with the line endings
//! and the final newline of that version.

use std::collections::HashMap;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::State;

use crate::Shared;
use crate::file_preview::{MAX_BYTES, Watches, is_binary, read_up_to};

/// The hash of a file's content, as `preview_read` sends it and `preview_write` expects it.
pub(crate) fn content_hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The answer of `preview_write`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Written {
    /// The file holds the new text; `hash` is the one of what is on disk now.
    Saved { hash: String },
    /// The file is not the version the caller expected (changed, deleted or created since).
    /// Nothing was written.
    Conflict,
}

/// The hash of the app's last write of each file, so its watch does not report it (#1337).
#[derive(Clone, Default)]
pub struct OwnWrites(Arc<Mutex<HashMap<PathBuf, String>>>);

impl OwnWrites {
    /// Also serializes the writes: it is held from the check of a file until its rename.
    fn lock(&self) -> MutexGuard<'_, HashMap<PathBuf, String>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether `path` still holds what the app wrote. Any other content ends that: a later change
    /// back to it is a change from outside.
    pub(crate) fn is_own(&self, path: &Path) -> bool {
        let mut written = self.lock();
        let Some(hash) = written.get(path) else {
            return false;
        };
        let own = read_up_to(path, MAX_BYTES + 1).is_ok_and(|bytes| content_hash(&bytes) == *hash);
        if !own {
            written.remove(path);
        }
        own
    }
}

const OUTSIDE: &str = "The file is outside the open spaces";

/// The file a write of `path` replaces, with every symlink resolved. `None` when its directory
/// does not exist.
fn target_of(path: &Path) -> Result<Option<PathBuf>, String> {
    match path.symlink_metadata() {
        Ok(_) => path.canonicalize().map(Some).map_err(|e| match e.kind() {
            ErrorKind::NotFound => "The link leads to a file that does not exist".to_owned(),
            _ => e.to_string(),
        }),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
                return Err("Not a file".into());
            };
            match parent.canonicalize() {
                Ok(parent) => Ok(Some(parent.join(name))),
                Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e.to_string()),
            }
        }
        Err(e) => Err(e.to_string()),
    }
}

/// `new` with the line ending most lines of `old` use, and with a final newline exactly when
/// `old` had one. An empty `old` has no convention; an emptied text stays empty.
fn keep_conventions(old: &str, new: &str) -> String {
    let mut text = new.replace("\r\n", "\n").replace('\r', "\n");
    if old.is_empty() {
        return text;
    }
    if !old.ends_with(['\n', '\r']) {
        text.truncate(text.trim_end_matches('\n').len());
    } else if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let crlf = old.matches("\r\n").count();
    let lf = old.matches('\n').count() - crlf;
    let cr = old.matches('\r').count() - crlf;
    if crlf > lf && crlf >= cr {
        text.replace('\n', "\r\n")
    } else if cr > lf && cr > crlf {
        text.replace('\n', "\r")
    } else {
        text
    }
}

/// The content of the file `target` that a write would replace, `None` when there is none.
/// A file the preview does not show as text is refused.
fn current(target: &Path) -> Result<Option<(String, std::fs::Permissions)>, String> {
    let meta = match std::fs::metadata(target) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    if !meta.is_file() {
        return Err("Not a file".into());
    }
    let too_large = "The file is too large to edit";
    if meta.len() > MAX_BYTES {
        return Err(too_large.into());
    }
    let bytes = read_up_to(target, MAX_BYTES + 1)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(too_large.into());
    }
    let binary = "The file is binary";
    if is_binary(&bytes) {
        return Err(binary.into());
    }
    let text = String::from_utf8(bytes).map_err(|_| binary.to_owned())?;
    Ok(Some((text, meta.permissions())))
}

/// Replaces `target` by a file with `bytes`: a temporary file in the same directory, then a
/// rename. `permissions` are those of the replaced file; a new file gets the default ones.
fn replace(
    target: &Path,
    bytes: &[u8],
    permissions: Option<std::fs::Permissions>,
) -> std::io::Result<()> {
    let dir = target.parent().ok_or(ErrorKind::InvalidInput)?;
    let mut builder = tempfile::Builder::new();
    builder.prefix(".poimen-write-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Narrowed by the umask, as for any new file.
        builder.permissions(std::fs::Permissions::from_mode(0o666));
    }
    let mut file = builder.tempfile_in(dir)?;
    file.write_all(bytes)?;
    if let Some(permissions) = permissions {
        file.as_file().set_permissions(permissions)?;
    }
    file.as_file().sync_all()?;
    file.persist(target).map_err(|e| e.error)?;
    Ok(())
}

/// Writes `text` to the absolute `path` when the file there has the hash `expected` (`None`: when
/// there is no file) and lies, with every symlink resolved, inside one of the directories `roots`.
pub fn write(
    path: &str,
    text: &str,
    expected: Option<&str>,
    roots: &[PathBuf],
    own: &OwnWrites,
) -> Result<Written, String> {
    let given = Path::new(path);
    if !given.is_absolute() || path.contains('\0') {
        return Err("The path is not absolute".into());
    }
    if is_binary(text.as_bytes()) {
        return Err("The text is binary".into());
    }
    let mut written = own.lock();
    let Some(target) = target_of(given)? else {
        return match expected {
            Some(_) => Ok(Written::Conflict),
            None => Err("The directory of the file does not exist".into()),
        };
    };
    if !roots
        .iter()
        .filter_map(|root| root.canonicalize().ok())
        .any(|root| target.starts_with(root))
    {
        return Err(OUTSIDE.into());
    }
    let (text, permissions) = match (current(&target)?, expected) {
        (None, None) => (text.to_owned(), None),
        (Some((old, permissions)), Some(hash)) if content_hash(old.as_bytes()) == hash => {
            if permissions.readonly() {
                return Err("The file is read-only".into());
            }
            (keep_conventions(&old, text), Some(permissions))
        }
        _ => return Ok(Written::Conflict),
    };
    if text.len() as u64 > MAX_BYTES {
        return Err("The text is too large to save".into());
    }
    replace(&target, text.as_bytes(), permissions).map_err(|e| e.to_string())?;
    let hash = content_hash(text.as_bytes());
    written.insert(given.to_path_buf(), hash.clone());
    Ok(Written::Saved { hash })
}

/// Saves the text of the preview tab of `path`; the directories of the open spaces of this machine
/// are the only ones written to.
#[tauri::command]
pub async fn preview_write(
    backend: State<'_, Shared>,
    watches: State<'_, Watches>,
    path: String,
    text: String,
    expected_hash: Option<String>,
) -> Result<Written, String> {
    let own = watches.own.clone();
    crate::on_backend(backend.inner(), move |b| {
        let roots: Vec<PathBuf> = b
            .snapshot()
            .map_err(|e| e.to_string())?
            .spaces
            .into_iter()
            .filter_map(|space| space.cwd)
            .map(PathBuf::from)
            .collect();
        write(&path, &text, expected_hash.as_deref(), &roots, &own)
    })
    .await
}

#[cfg(test)]
#[path = "file_write_tests.rs"]
mod tests;
