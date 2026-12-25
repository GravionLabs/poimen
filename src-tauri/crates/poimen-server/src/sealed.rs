//! The state directories of servers that have shut down: nothing is written there any more. Threads
//! of a server (the sweepers, the relay client, connections) can outlive its `server.shutdown`, so
//! every write below the state directory asks [`writing`] first. The next [`crate::Server::bind`]
//! on the directory opens it again.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard};

use poimen_core::sandbox_roots::{self, Roots};

struct Dirs {
    sealed: Vec<PathBuf>,
    /// The paths that are written right now.
    writing: Vec<PathBuf>,
}

static DIRS: Mutex<Dirs> = Mutex::new(Dirs {
    sealed: Vec::new(),
    writing: Vec::new(),
});
static WRITTEN: Condvar = Condvar::new();

fn dirs() -> MutexGuard<'static, Dirs> {
    DIRS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A write under way; [`seal`] waits until it is dropped.
pub(crate) struct Writing(PathBuf);

impl Drop for Writing {
    fn drop(&mut self) {
        let mut dirs = dirs();
        if let Some(at) = dirs.writing.iter().position(|p| *p == self.0) {
            dirs.writing.swap_remove(at);
        }
        WRITTEN.notify_all();
    }
}

/// Announces a write of `path`; fails when it is in a sealed directory. Hold the result for as long
/// as the write lasts.
pub(crate) fn writing(path: &Path) -> io::Result<Writing> {
    let mut dirs = dirs();
    if dirs.sealed.iter().any(|dir| path.starts_with(dir)) {
        return Err(io::Error::other("the server is shut down"));
    }
    dirs.writing.push(path.to_path_buf());
    Ok(Writing(path.to_path_buf()))
}

/// [`sandbox_roots::record`] in the settings directory `dir`, which is below the state directory.
pub(crate) fn record_roots(
    dir: &Path,
    worktree: &Path,
    roots: Roots,
    absent: Vec<PathBuf>,
) -> io::Result<()> {
    let _writing = writing(dir)?;
    sandbox_roots::record(dir, worktree, roots, absent)
}

/// Refuses every write in the directory of `state_file` from now on and waits for those under way.
pub(crate) fn seal(state_file: &Path) {
    let Some(dir) = state_dir(state_file) else {
        return;
    };
    let mut dirs = dirs();
    dirs.sealed.push(dir.to_path_buf());
    while dirs.writing.iter().any(|p| p.starts_with(dir)) {
        dirs = WRITTEN.wait(dirs).unwrap_or_else(|e| e.into_inner());
    }
}

/// Opens the directory of `state_file` again, for the server that holds its lock now.
pub(crate) fn unseal(state_file: &Path) {
    if let Some(dir) = state_dir(state_file) {
        dirs().sealed.retain(|sealed| sealed != dir);
    }
}

/// A state file without a directory (a bare name) has none to seal.
fn state_dir(state_file: &Path) -> Option<&Path> {
    state_file.parent().filter(|d| !d.as_os_str().is_empty())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use poimen_client::Client;

    use super::*;
    use crate::test_dir::server_dir::{self, ServerDir};
    use crate::{Config, Server};

    /// Shuts the server down and waits until it released the lock next to its socket.
    fn shut_down(socket: &Path) {
        Client::new(socket).shutdown().unwrap();
        let lock = socket.with_file_name("server.lock");
        let lock = std::fs::File::options().write(true).open(lock).unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        while lock.try_lock().is_err() {
            assert!(Instant::now() < deadline, "still locked");
            std::thread::yield_now();
        }
    }

    // What the threads of a server do that outlive it, the relay client's among them.
    #[test]
    fn after_its_shutdown_a_server_writes_nothing_to_its_state_directory() {
        let dir = ServerDir::new("poimen-sealed-");
        let state = dir.join("state");
        let config = Config {
            socket: dir.join("run").join("server.sock"),
            state_file: state.join("server.json"),
            history_dir: state.join("history"),
            scrollback: 1000,
            home: None,
            pty_host: server_dir::pty_host(&dir),
        };
        let server = Server::bind(config.clone()).unwrap();
        let shared = Arc::clone(&server.shared);
        dir.serve(server);
        shut_down(&config.socket);

        let log = state.join("server.log");
        let before = std::fs::read_to_string(&log).unwrap();
        shared.log("relay", "ws://127.0.0.1:1 left: reset");
        assert_eq!(std::fs::read_to_string(&log).unwrap(), before);
        // Writers that would create their directory, such as the sampler's file.
        let samples = state.join("samples").join("resources.jsonl");
        let line = ["{}".to_string()];
        assert!(crate::resources::resources_file::append(&samples, 1024, &line).is_err());
        assert!(!samples.exists());

        // The next server of the directory writes again.
        // Another socket: on Windows the old server's pipe stays as long as this process runs.
        let next = ServerDir::bind_after_restart(&Config {
            socket: dir.join("run2").join("server.sock"),
            ..config
        });
        let next_shared = Arc::clone(&next.shared);
        dir.serve(next);
        next_shared.log("server", "written again");
        let after = std::fs::read_to_string(&log).unwrap();
        assert!(after.contains("server written again"), "{after}");
    }

    // A start in a sandbox can end after the shutdown: its git commands take long.
    #[test]
    fn no_sandbox_record_is_written_after_the_shutdown() {
        let dir = ServerDir::new("poimen-sealed-roots-");
        let state = dir.join("state").join("server.json");
        let settings = state.with_file_name("sandbox");
        let record = || record_roots(&settings, &dir.join("wt"), Roots::default(), Vec::new());
        seal(&state);
        assert!(record().is_err());
        assert!(!state.parent().unwrap().exists());
        unseal(&state);
        record().unwrap();
        assert!(settings.is_dir());
    }

    #[test]
    fn a_sealed_directory_refuses_writes_until_it_is_opened_again() {
        let state = Path::new("/sealed-test/a/server.json");
        seal(state);
        assert!(writing(Path::new("/sealed-test/a/history/t1")).is_err());
        assert!(writing(Path::new("/sealed-test/ab/server.log")).is_ok());
        unseal(state);
        assert!(writing(Path::new("/sealed-test/a/server.log")).is_ok());
    }

    #[test]
    fn sealing_waits_for_the_writes_under_way() {
        let under_way = writing(Path::new("/sealed-test/b/server.log")).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            seal(Path::new("/sealed-test/b/server.json"));
            tx.send(()).unwrap();
        });
        // Sealed already, so new writes are refused while the seal still waits.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while writing(Path::new("/sealed-test/b/x")).is_ok() {
            assert!(std::time::Instant::now() < deadline, "never sealed");
            std::thread::yield_now();
        }
        assert!(rx.try_recv().is_err());
        drop(under_way);
        rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
    }
}
