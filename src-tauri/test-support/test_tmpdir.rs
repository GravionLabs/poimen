//! [`base`]: the directory in which the tests make their directories for sockets, the one place that
//! chooses it (include it with `#[path]`; `server_dir.rs` includes it itself). `TEST_TMPDIR` is not
//! poimen's own name, so that one setting of a machine serves the tests of every repository.
#![allow(dead_code)] // Each test binary uses its own part.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The variable that names the directory, on Unix.
pub const VARIABLE: &str = "TEST_TMPDIR";
/// The bytes a socket path may have: `sun_path` of macOS (104, with the closing NUL).
const SOCKET_PATH: usize = 103;
/// The bytes the directory may have; the rest of [`SOCKET_PATH`] is for what the tests make in it.
pub const MAX_LEN: usize = 40;
/// Marks the process of [`rerun`].
const CHILD: &str = "TEST_TMPDIR_CHILD";

/// On Unix `TEST_TMPDIR` when set and not empty, else `/tmp`: a socket path has a limit of about
/// 100 bytes and `TMPDIR` may be long. Else the temp directory.
///
/// Panics when `TEST_TMPDIR` names a directory the tests cannot use.
pub fn base() -> PathBuf {
    if !cfg!(unix) {
        return std::env::temp_dir();
    }
    choose(std::env::var_os(VARIABLE).as_deref()).unwrap_or_else(|why| panic!("{why}"))
}

/// The directory for `value` of the variable, or why it cannot be used.
pub fn choose(value: Option<&OsStr>) -> Result<PathBuf, String> {
    let Some(value) = value.filter(|v| !v.is_empty()) else {
        return Ok("/tmp".into());
    };
    let dir = Path::new(value);
    let refused = |what: &str| {
        Err(format!(
            "{VARIABLE}={} {what}: it names an existing directory by an absolute path of at most \
             {MAX_LEN} bytes, so that a socket path below it stays under the limit of \
             {SOCKET_PATH} bytes",
            dir.display()
        ))
    };
    if !dir.is_absolute() {
        return refused("is not absolute");
    }
    // Tests use the resolved path, which is the longer one behind a link.
    let Ok(resolved) = dir.canonicalize() else {
        return refused("does not exist");
    };
    if !resolved.is_dir() {
        return refused("is not a directory");
    }
    if dir.as_os_str().len().max(resolved.as_os_str().len()) > MAX_LEN {
        return refused("is too long");
    }
    Ok(dir.to_path_buf())
}

/// Whether this is the process [`rerun`] started.
pub fn is_rerun() -> bool {
    std::env::var_os(CHILD).is_some()
}

/// Runs the test `name` of `module` (`module_path!()`) again with `command` (this test binary,
/// without the variables a test must not inherit) and `TEST_TMPDIR=value`, so a test sees the
/// variable without setting it in its own process.
pub fn rerun(mut command: Command, module: &str, name: &str, value: impl AsRef<OsStr>) -> Output {
    // `module_path!()` starts with the crate, the names of the test runner do not.
    let module = module.split_once("::").map_or("", |(_, rest)| rest);
    let test = match module {
        "" => name.to_owned(),
        _ => format!("{module}::{name}"),
    };
    command
        .args(["--exact", &test, "--nocapture"])
        .env(VARIABLE, value)
        .env(CHILD, "1")
        .output()
        .expect("the test binary runs")
}
