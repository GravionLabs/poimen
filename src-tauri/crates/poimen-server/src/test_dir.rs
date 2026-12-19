#![cfg(test)]
//! A test directory under the system temp directory that is removed when the guard drops, also when
//! the test panics. A test that makes a directory under `temp_dir()` by hand leaves it behind when an
//! assertion fails; `pnpm ratchets` (`test-temp-dirs`) rejects that. Keep the guard in a variable for
//! as long as the test uses the path (docs/agents/tests.md).
use std::ops::Deref;
use std::path::Path;

/// [`ServerDir`](server_dir::ServerDir), for the unit tests that run a server.
#[path = "../../../test-support/server_dir.rs"]
pub(crate) mod server_dir;

pub(crate) struct TestDir(tempfile::TempDir);

impl TestDir {
    /// A new directory named `poimen-<name>-<random>` in the system temp directory.
    pub(crate) fn new(name: &str) -> Self {
        Self(
            tempfile::Builder::new()
                .prefix(&format!("poimen-{name}-"))
                .tempdir()
                .expect("a test directory"),
        )
    }
}

impl Deref for TestDir {
    type Target = Path;

    fn deref(&self) -> &Path {
        self.0.path()
    }
}

impl AsRef<Path> for TestDir {
    fn as_ref(&self) -> &Path {
        self.0.path()
    }
}
