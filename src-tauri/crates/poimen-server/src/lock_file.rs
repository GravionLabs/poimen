//! The single-instance locks: `server.lock` beside the socket (whoever holds it is the only one to
//! judge the socket entry stale) and `server.lock` in the state directory (whoever holds it is the
//! only one to read and write `server.json`, the history and the logs there).

use std::fmt;
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};

#[cfg(unix)]
use poimen_protocol as proto;

const NAME: &str = "server.lock";

/// Why [`crate::Server::bind`] did not start a server.
#[derive(Debug)]
pub enum StartError {
    /// Another server answers on the socket.
    AlreadyRunning(PathBuf),
    /// Another server holds the state directory, on the socket it wrote there when readable.
    StateInUse {
        state_dir: PathBuf,
        socket: Option<PathBuf>,
    },
    Io(io::Error),
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StartError::AlreadyRunning(p) => {
                write!(f, "poimen-server already runs on {}", p.display())
            }
            StartError::StateInUse { state_dir, socket } => {
                write!(f, "another poimen-server uses {}", state_dir.display())?;
                socket
                    .as_ref()
                    .map_or(Ok(()), |s| write!(f, " (on {})", s.display()))
            }
            StartError::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for StartError {}

impl From<io::Error> for StartError {
    fn from(e: io::Error) -> Self {
        StartError::Io(e)
    }
}

/// The locks a server holds until its `server.shutdown` is done; dropping it frees them.
pub(crate) struct Held {
    _files: Vec<File>,
}

/// Takes the socket directory's lock, then the state directory's (once when both are the same
/// directory: two handles of one file conflict within one process). The state lock names the
/// socket of its holder, so a refused start can say where the running server listens.
pub(crate) fn acquire(socket: &Path, state_file: &Path) -> Result<Held, StartError> {
    let mut held = Vec::new();
    let socket_dir = socket.parent().filter(|d| !d.as_os_str().is_empty());
    if let Some(dir) = socket_dir {
        let file = open_lock(dir)?;
        if file.try_lock().is_err() {
            return Err(StartError::AlreadyRunning(socket.to_path_buf()));
        }
        held.push(file);
    }
    let Some(state_dir) = state_file.parent().filter(|d| !d.as_os_str().is_empty()) else {
        return Ok(Held { _files: held });
    };
    crate::store::create_private_dir(state_dir)?;
    if socket_dir.is_some_and(|s| same_dir(s, state_dir)) {
        crate::sealed::unseal(state_file);
        return Ok(Held { _files: held });
    }
    let mut file = open_file(&state_dir.join(NAME))?;
    if file.try_lock().is_err() {
        return Err(StartError::StateInUse {
            state_dir: state_dir.to_path_buf(),
            socket: holder(&mut file),
        });
    }
    // Best effort: the name only improves the message of a refused start.
    let _ = file.set_len(0);
    let _ = file.write_all(socket.as_os_str().as_encoded_bytes());
    held.push(file);
    // The holder of the lock writes there again, also after an earlier server of this process.
    crate::sealed::unseal(state_file);
    Ok(Held { _files: held })
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// The socket the holder of a state lock wrote, when it can be read (Windows locks the bytes).
fn holder(file: &mut File) -> Option<PathBuf> {
    let mut text = String::new();
    file.rewind().ok()?;
    file.read_to_string(&mut text).ok()?;
    Some(PathBuf::from(text)).filter(|p| !p.as_os_str().is_empty())
}

/// Creates the socket directory and opens its `server.lock`. Unix: the directory is 0700 (an
/// existing one is tightened if ours, refused otherwise).
#[cfg(unix)]
fn open_lock(dir: &Path) -> io::Result<File> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    proto::check_private_dir(dir, true)?;
    open_file(&dir.join(NAME))
}

/// Creates the socket directory and opens its `server.lock`. Windows: no modes; the pipe's DACL
/// and the per-user directory protect the server.
#[cfg(not(unix))]
fn open_lock(dir: &Path) -> io::Result<File> {
    std::fs::create_dir_all(dir)?;
    open_file(&dir.join(NAME))
}

/// Opens a lock file (Unix: mode 0600), creating it.
fn open_file(path: &Path) -> io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.create(true).truncate(false).read(true).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}
