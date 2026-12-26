//! Reads a growing file line by line.

use std::fs::{File, Metadata};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::SystemTime;

/// What tells a file from another one at the same path: its number in the file system and its
/// creation time. The time alone is not enough: two files can be created within one clock tick.
type Identity = (Option<(u64, u64)>, Option<SystemTime>);

#[cfg(unix)]
fn file_number(_file: &File, meta: &Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some((meta.dev(), meta.ino()))
}

/// The volume serial number and the file index.
#[cfg(windows)]
fn file_number(file: &File, _meta: &Metadata) -> Option<(u64, u64)> {
    let info = winapi_util::file::information(file).ok()?;
    Some((info.volume_serial_number(), info.file_index()))
}

fn identity(file: &File, meta: &Metadata) -> Identity {
    (file_number(file, meta), meta.created().ok())
}

/// Reads the lines a file gained since the last call. A half-written last line waits for its
/// newline; a file that shrank (rewritten) is read from the start again, and with
/// [`detect_replaced`](Self::detect_replaced) also one that another file took the place of.
#[derive(Debug)]
pub struct Tailer {
    path: PathBuf,
    offset: u64,
    partial: Vec<u8>,
    detect_replaced: bool,
    identity: Option<Identity>,
    restarted: bool,
}

impl Tailer {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            offset: 0,
            partial: Vec::new(),
            detect_replaced: false,
            identity: None,
            restarted: false,
        }
    }

    /// Also starts over when the path names another file than at the last read.
    pub(crate) fn detect_replaced(&mut self) {
        self.detect_replaced = true;
    }

    /// Whether the last [`read_new`](Self::read_new) started the file over.
    pub(crate) fn restarted(&self) -> bool {
        self.restarted
    }

    pub fn read_new(&mut self) -> Vec<String> {
        self.restarted = false;
        let Ok(mut file) = File::open(&self.path) else {
            return Vec::new();
        };
        let meta = file.metadata();
        let len = meta.as_ref().map(Metadata::len).unwrap_or(0);
        let replaced = self.detect_replaced
            && meta.is_ok_and(|m| {
                let now = identity(&file, &m);
                self.identity.replace(now).is_some_and(|old| old != now)
            });
        if len < self.offset || replaced {
            self.restarted = self.offset > 0;
            self.offset = 0;
            self.partial.clear();
        }
        if len == self.offset || file.seek(SeekFrom::Start(self.offset)).is_err() {
            return Vec::new();
        }
        let mut bytes = Vec::new();
        if file.read_to_end(&mut bytes).is_err() {
            return Vec::new();
        }
        self.offset += bytes.len() as u64;
        self.partial.extend(bytes);
        // One pass; only the bytes after the last newline stay for the next read.
        let Some(last) = self.partial.iter().rposition(|b| *b == b'\n') else {
            return Vec::new();
        };
        let tail = self.partial.split_off(last + 1);
        let complete = std::mem::replace(&mut self.partial, tail);
        complete[..last]
            .split(|b| *b == b'\n')
            .map(|line| String::from_utf8_lossy(line).trim().to_owned())
            .filter(|text| !text.is_empty())
            .collect()
    }
}
