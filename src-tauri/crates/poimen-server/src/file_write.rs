//! `file.write` (#1013): a file of a client (a pasted image, a dropped file) written into this
//! server's own cache directory, `<state dir>/files/<upload>/<name>`, whose path the client types
//! into a terminal. The server builds the path: the client gives a bare file name, refused when it
//! has a separator, and the upload id is the server's own. Uploads older than 24 hours are removed.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use poimen_protocol::{
    ErrorCode, FILE_WRITE_MAX_BYTES, FILE_WRITE_MAX_CHUNK, FileWrite, FileWriteResult, decode_bytes,
};
use serde_json::json;

use crate::{ApiResult, Server, Shared, not_found};

/// Age after which an upload is removed.
const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// The longest file name (bytes), the limit of the usual file systems.
const MAX_NAME: usize = 255;

type Refusal = (ErrorCode, String);

fn invalid(message: impl Into<String>) -> Refusal {
    (ErrorCode::InvalidParams, message.into())
}

fn failed(path: &Path, e: &io::Error) -> Refusal {
    let message = format!("cannot write {}: {e}", path.display());
    (ErrorCode::Internal, message)
}

/// A bare file name: no separator of any system, no `.` or `..`, no control character (the path is
/// typed into a terminal).
fn check_name(name: &str) -> Result<(), Refusal> {
    if name.contains(['/', '\\']) {
        return Err(invalid("the file name has a path separator"));
    }
    // `file_name` is `None` for `..` and differs from the name with a Windows drive prefix.
    let bare = Path::new(name).file_name().is_some_and(|f| f == name);
    if !bare || name == "." || name.len() > MAX_NAME || name.chars().any(char::is_control) {
        return Err(invalid("the file name is not valid"));
    }
    Ok(())
}

/// The shape of the ids [`Shared::secret_id`] gives: nothing that could leave the directory.
fn is_upload_id(id: &str) -> bool {
    let allowed = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    !id.is_empty() && id.len() <= 64 && id.bytes().all(allowed)
}

/// The bytes of a chunk that fits its file and the limits.
fn check_chunk(p: &FileWrite) -> Result<Vec<u8>, Refusal> {
    check_name(&p.name)?;
    if p.size == 0 {
        return Err(invalid("the file is empty"));
    }
    if p.size > FILE_WRITE_MAX_BYTES {
        return Err(invalid("the file is larger than 20 MiB"));
    }
    let data = decode_bytes(&p.data).map_err(|e| invalid(format!("data is not base64: {e}")))?;
    if data.is_empty() || data.len() > FILE_WRITE_MAX_CHUNK {
        return Err(invalid("a chunk has 1 byte to 1 MiB"));
    }
    if p.offset
        .checked_add(data.len() as u64)
        .is_none_or(|end| end > p.size)
    {
        return Err(invalid("the chunk is past the end of the file"));
    }
    Ok(data)
}

/// Creates the directory for this user only.
fn private_dir(dir: &Path, recursive: bool) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(recursive);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}

/// Opens the new file of an upload; an existing one is never overwritten.
fn create(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

/// Removes the uploads of `root` last begun [`MAX_AGE`] or longer before `now`; links are removed,
/// never followed.
fn sweep(root: &Path, now: SystemTime) {
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        let old = (meta.modified().ok())
            .and_then(|m| now.duration_since(m).ok())
            .is_some_and(|age| age >= MAX_AGE);
        if old && meta.is_dir() {
            let _ = fs::remove_dir_all(entry.path());
        } else if old {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Opens the file of a chunk: a new upload, or the file of `p.upload` that has `p.offset` bytes.
fn open(shared: &Shared, root: &Path, p: &FileWrite) -> Result<(String, PathBuf, File), Refusal> {
    let Some(id) = &p.upload else {
        if p.offset != 0 {
            return Err(invalid("the first chunk starts at 0"));
        }
        let id = shared.secret_id("f");
        let dir = root.join(&id);
        private_dir(&dir, false).map_err(|e| failed(&dir, &e))?;
        let path = dir.join(&p.name);
        let file = create(&path).map_err(|e| {
            let _ = fs::remove_dir_all(&dir);
            failed(&path, &e)
        })?;
        return Ok((id, path, file));
    };
    if !is_upload_id(id) {
        return Err(invalid("the upload id is not valid"));
    }
    let path = root.join(id).join(&p.name);
    let meta = fs::symlink_metadata(&path).map_err(|_| not_found("upload", id))?;
    if !meta.is_file() || meta.len() != p.offset {
        let message = format!("the upload has {} bytes", meta.len());
        return Err((ErrorCode::Conflict, message));
    }
    let file = OpenOptions::new().append(true).open(&path);
    Ok((
        id.clone(),
        path.clone(),
        file.map_err(|e| failed(&path, &e))?,
    ))
}

pub(crate) fn file_write(shared: &Arc<Shared>, p: FileWrite) -> ApiResult {
    let data = check_chunk(&p)?;
    let root = shared.files_dir();
    let _writing = crate::sealed::writing(&root).map_err(|e| failed(&root, &e))?;
    private_dir(&root, true).map_err(|e| failed(&root, &e))?;
    #[cfg(unix)]
    poimen_protocol::check_private_dir(&root, true).map_err(|e| failed(&root, &e))?;
    shared.file_sweep();
    let (upload, path, mut file) = open(shared, &root, &p)?;
    if let Err(e) = file.write_all(&data) {
        // A part that cannot be continued (a full disk) is not left behind.
        let _ = fs::remove_dir_all(root.join(&upload));
        return Err(failed(&path, &e));
    }
    let received = p.offset + data.len() as u64;
    Ok(json!(FileWriteResult {
        upload,
        received,
        path: (received == p.size).then(|| path.to_string_lossy().into_owned()),
    }))
}

impl Shared {
    /// The cache directory of `file.write`, beside `server.json`.
    fn files_dir(&self) -> PathBuf {
        self.state_file.with_file_name("files")
    }

    /// Removes the uploads older than 24 hours.
    pub(crate) fn file_sweep(&self) {
        let clock = Arc::clone(&self.clock.read().unwrap_or_else(|e| e.into_inner()));
        sweep(
            &self.files_dir(),
            UNIX_EPOCH + Duration::from_millis(clock()),
        );
    }
}

impl Server {
    /// One removal of old `file.write` uploads; `serve` runs it on a timer, tests call it.
    #[doc(hidden)]
    pub fn file_sweeper(&self) -> impl Fn() + Send + Sync + 'static {
        let shared = Arc::clone(&self.shared);
        move || shared.file_sweep()
    }
}

#[cfg(test)]
#[path = "file_write_tests.rs"]
mod tests;
