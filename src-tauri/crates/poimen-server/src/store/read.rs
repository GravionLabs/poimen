//! Reading `server.json` and its backup, and why a start is refused. A file that cannot be read
//! says nothing about its content, so it is not damaged: the read is tried again, then the start
//! is refused.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use super::{Parsed, RawFile, VERSION};

/// How often a failing read is tried, [`TRY_AGAIN_AFTER`] apart: about one second, far below the
/// time the clients wait for a started server.
pub(super) const TRIES: u32 = 5;
pub(super) const TRY_AGAIN_AFTER: Duration = Duration::from_millis(200);

/// Why the server does not start with the state files it has.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    /// A file written by a newer server: this one neither reads nor writes it.
    Newer { file: PathBuf, found: u64 },
    /// A damaged file could not be moved aside: a save would overwrite the good copy with it.
    Stuck { file: PathBuf, cause: String },
    /// A file that is needed could not be read; nothing is known about its content.
    Unreadable { file: PathBuf, cause: String },
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Newer { file, found } => write!(
                f,
                "{} has version {found}, this poimen-server knows version {VERSION}; update poimen-server, nothing was changed",
                file.display()
            ),
            Self::Stuck { file, cause } => write!(
                f,
                "{} is damaged and could not be moved aside: {cause}",
                file.display()
            ),
            Self::Unreadable { file, cause } => write!(
                f,
                "{} cannot be read: {cause}; nothing was changed",
                file.display()
            ),
        }
    }
}

pub(super) enum Read {
    Missing,
    Good(Box<Parsed>),
    Newer(u64),
    Damaged(String),
}

/// The content of the file, tried up to [`TRIES`] times. A missing file and one that is not UTF-8
/// are answers about the file, so they are not tried again.
fn read_text(
    path: &Path,
    read: &mut impl FnMut(&Path) -> io::Result<String>,
    wait: &mut impl FnMut(Duration),
) -> io::Result<String> {
    let mut tries = 1;
    loop {
        match read(path) {
            Err(e)
                if tries < TRIES
                    && !matches!(
                        e.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::InvalidData
                    ) =>
            {
                wait(TRY_AGAIN_AFTER);
                tries += 1;
            }
            done => return done,
        }
    }
}

/// What `path` holds, read with `read`; `wait` passes the time between two tries.
pub(super) fn read_file(
    path: &Path,
    read: &mut impl FnMut(&Path) -> io::Result<String>,
    wait: &mut impl FnMut(Duration),
) -> Result<Read, Refused> {
    #[derive(Deserialize)]
    struct Probe {
        version: Option<u64>,
    }
    let text = match read_text(path, read, wait) {
        Ok(text) => text,
        Err(e) => {
            return match e.kind() {
                io::ErrorKind::NotFound => Ok(Read::Missing),
                io::ErrorKind::InvalidData => Ok(Read::Damaged(e.to_string())),
                _ => Err(Refused::Unreadable {
                    file: path.to_path_buf(),
                    cause: e.to_string(),
                }),
            };
        }
    };
    Ok(match serde_json::from_str::<Probe>(&text) {
        Ok(Probe { version: Some(v) }) if v > VERSION => Read::Newer(v),
        Ok(_) => match serde_json::from_str::<RawFile>(&text) {
            Ok(raw) => Read::Good(Box::new(Parsed::new(raw))),
            Err(e) => Read::Damaged(e.to_string()),
        },
        Err(e) => Read::Damaged(e.to_string()),
    })
}
