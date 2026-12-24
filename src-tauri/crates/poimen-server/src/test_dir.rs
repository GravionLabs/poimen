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
/// The environment of the processes those tests start.
#[path = "../../../test-support/test_env.rs"]
pub(crate) mod test_env;

/// Runs work that could hang on a thread of its own, so the test fails instead of never ending.
pub(crate) fn within_deadline<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(work()));
    rx.recv_timeout(std::time::Duration::from_secs(30))
        .expect("the work hangs or panicked")
}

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
