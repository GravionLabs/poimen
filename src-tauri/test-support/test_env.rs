//! [`command`]: the environment of every process a test starts (include it with `#[path]`).
//!
//! A test run started in a poimen terminal inherits `POIMEN_SOCKET`, `POIMEN_SERVER` and more,
//! which point at the running server; the user's home holds that server's state and agent config.
#![allow(dead_code)] // Each test binary uses its own part.

use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::Command;

/// The names of the variables of this process that no process of a test may inherit.
pub fn inherited() -> impl Iterator<Item = OsString> {
    std::env::vars_os().map(|(name, _)| name).filter(is_live)
}

fn is_live(name: &OsString) -> bool {
    let name = name.to_string_lossy().to_ascii_uppercase();
    name.starts_with("POIMEN_") || name.starts_with("HERDR_")
}

/// `program` without any of the [`inherited`] variables and with `home`, a directory of the test,
/// as the home directory. What the caller sets afterwards wins.
#[allow(clippy::disallowed_methods)] // A test process: no GUI app, no window to hide.
pub fn command(program: impl AsRef<OsStr>, home: impl AsRef<Path>) -> Command {
    let mut command = Command::new(program);
    for name in inherited() {
        command.env_remove(name);
    }
    command
        .env("HOME", home.as_ref())
        .env("USERPROFILE", home.as_ref());
    command
}

/// [`command`] for a process that writes nothing to a home directory, such as `kill -0`.
pub fn probe(program: impl AsRef<OsStr>) -> Command {
    command(program, std::env::temp_dir())
}
