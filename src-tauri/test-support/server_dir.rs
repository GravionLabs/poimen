//! [`ServerDir`]: the directory of a test that runs a server or PTY hosts, shared by the integration
//! tests of `poimen-server`, `poimen-console` and `poimen-pty-host` (include it with `#[path]`, with
//! `test_env.rs` as its sibling `test_env`).
//!
//! A server that still runs writes `server.json` and `server.log` and so brings a removed directory
//! back. The guard therefore ends the servers and their terminals first, waits for that, and only
//! then removes the directory, also when the test panics.
#![allow(dead_code)] // Each test binary uses its own part.

use std::io::{BufRead, BufReader, Write};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::transport::{self, Conn, Entry};
use poimen_protocol::host::{ClientMessage, HostMessage, HostStart, parse_host_line, to_line};
use poimen_server::{Config, Dependencies, PtyHost, Server, StartError};

use super::test_env;

/// The one choice of the base directory, for `server_dir::test_tmpdir::base()`.
#[path = "test_tmpdir.rs"]
pub mod test_tmpdir;

/// The safety net of every wait below.
const END: Duration = Duration::from_secs(20);
/// How long a host gets to greet a new connection.
const HELLO: Duration = Duration::from_secs(2);

pub struct ServerDir {
    path: PathBuf,
    /// The sockets of the servers in this directory.
    sockets: Mutex<Vec<PathBuf>>,
    guard: Option<tempfile::TempDir>,
}

impl ServerDir {
    /// A new directory `<prefix><random>` for sockets, in [`test_tmpdir::base`].
    pub fn new(prefix: &str) -> Self {
        Self::new_in(&test_tmpdir::base(), prefix)
    }

    /// As [`ServerDir::new`], in `base`.
    pub fn new_in(base: &Path, prefix: &str) -> Self {
        let guard = tempfile::Builder::new()
            .prefix(prefix)
            // Short: a Unix socket path has a limit of about 100 bytes.
            .rand_bytes(5)
            .tempdir_in(base)
            .expect("a test directory");
        Self {
            path: guard.path().to_path_buf(),
            sockets: Mutex::default(),
            guard: Some(guard),
        }
    }

    /// The usual [`Config`] of a server in this directory, see [`config_in`].
    pub fn config(&self) -> Config {
        config_in(&self.path)
    }

    /// Serves `server` on a thread; the guard ends it.
    pub fn serve(&self, server: Server) {
        self.watch(server.socket());
        thread::spawn(move || server.serve());
    }

    /// Binds the next server of a test that restarts on the same state. The locks of the server
    /// just shut down can be held a moment longer by a child that another test of this process is
    /// just spawning (between its fork and exec), so a refused start is tried again.
    pub fn bind_after_restart(config: &Config) -> Server {
        Self::bind_after_restart_with(config, &Dependencies::default())
    }

    /// As [`ServerDir::bind_after_restart`], with the fakes of the test.
    pub fn bind_after_restart_with(config: &Config, dependencies: &Dependencies) -> Server {
        let deadline = Instant::now() + END;
        loop {
            match Server::bind_with(config.clone(), dependencies.clone()) {
                Err(StartError::AlreadyRunning(_) | StartError::StateInUse { .. })
                    if Instant::now() < deadline =>
                {
                    thread::yield_now();
                }
                server => return server.unwrap(),
            }
        }
    }

    /// Makes the guard end the server at `socket`, for one the test serves itself.
    pub fn watch(&self, socket: &Path) {
        // Never a server outside this directory, such as the user's.
        let canonical = self.path.canonicalize().expect("the test directory");
        assert!(
            socket.starts_with(&self.path) || socket.starts_with(canonical),
            "{} is not in the test directory",
            socket.display()
        );
        let mut sockets = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
        if !sockets.iter().any(|s| s == socket) {
            sockets.push(socket.to_path_buf());
        }
    }
}

/// The usual [`Config`] of a test server in `dir`: the socket `run/server.sock`, the state file
/// and the history in `state/`, 1000 lines of scrollback, no home and [`pty_host`] with `dir` as
/// the home of its terminals. A test names only what differs:
/// `Config { home: Some(home), ..dir.config() }`.
pub fn config_in(dir: &Path) -> Config {
    let state = dir.join("state");
    Config {
        socket: dir.join("run").join("server.sock"),
        state_file: state.join("server.json"),
        history_dir: state.join("history"),
        scrollback: 1000,
        home: None,
        pty_host: pty_host(dir),
    }
}

/// The PTY host of a test, in this process. Its terminals get `home`, the test's directory, as
/// their home directory and, of the variables this process inherited, only empty ones: the host
/// adds to the environment of the process and cannot remove from it.
pub fn pty_host(home: &Path) -> PtyHost {
    let home = home.display().to_string();
    PtyHost::launch(move |start: &HostStart| {
        let mut start = start.clone();
        let env = &mut start.spawn.env;
        for name in test_env::inherited() {
            env.entry(name.to_string_lossy().into_owned()).or_default();
        }
        env.entry("HOME".into()).or_insert_with(|| home.clone());
        poimen_pty_host::spawn_in_thread(&start)
    })
}

impl Deref for ServerDir {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for ServerDir {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl Drop for ServerDir {
    fn drop(&mut self) {
        let sockets = std::mem::take(&mut *self.sockets.lock().unwrap_or_else(|e| e.into_inner()));
        // All servers first: a host a running server still reads would be reported as vanished.
        for socket in &sockets {
            end_server(socket);
        }
        // What a server left running (`keep_terminals`) ends with the test.
        for socket in &sockets {
            end_hosts(socket);
        }
        let Some(guard) = self.guard.take() else {
            return;
        };
        let deadline = Instant::now() + END;
        // A thread that still finishes a write makes the removal fail with "not empty".
        while std::fs::remove_dir_all(guard.path()).is_err() && guard.path().exists() {
            if Instant::now() > deadline {
                eprintln!("could not remove {}", guard.path().display());
                break;
            }
            thread::yield_now();
        }
    }
}

/// Shuts the server at `socket` down with its terminals and waits until it is done: it releases the
/// lock next to its socket after the terminals are ended and the state is written.
fn end_server(socket: &Path) {
    // An error means no server answers; one that is just shutting down still holds the lock.
    let _ = Client::new(socket).shutdown();
    let Some(lock) = socket.parent().map(|d| d.join("server.lock")) else {
        return;
    };
    wait(&format!("the shutdown of {}", socket.display()), || {
        std::fs::File::options()
            .write(true)
            .open(&lock)
            .map_or(true, |f| f.try_lock().is_ok())
    });
}

/// Kills the PTY hosts next to `socket` and waits until each removed its endpoint.
fn end_hosts(socket: &Path) {
    let Some(dir) = socket.parent().map(|d| d.join("hosts")) else {
        return;
    };
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let endpoint = entry.path();
        if is_endpoint(&endpoint) {
            kill_host(&endpoint);
        }
    }
}

fn is_endpoint(path: &Path) -> bool {
    transport::inspect(path).is_ok_and(|e| e == Entry::Socket)
}

/// Ends the host at `endpoint` and waits until it removed the endpoint. One that does not greet is
/// gone already (a stale socket file), or is a test's scripted peer that is not listening any more.
fn kill_host(endpoint: &Path) {
    let (tx, rx) = mpsc::channel();
    let at = endpoint.to_path_buf();
    // On a thread: a named pipe has no read timeout.
    thread::spawn(move || send_kill(&at, &tx));
    // The greeting comes at once; the exit once the child's processes are gone.
    if rx.recv_timeout(HELLO).is_ok() && rx.recv_timeout(END).is_ok() {
        wait(
            &format!("the end of the host {}", endpoint.display()),
            || !is_endpoint(endpoint),
        );
    }
}

/// Asks the host to kill its child; reports its greeting, then its exit.
fn send_kill(endpoint: &Path, heard: &Sender<()>) {
    let Ok(conn) = Conn::connect(endpoint) else {
        return;
    };
    let mut reader = BufReader::new(conn.clone());
    let mut line = String::new();
    if !reader.read_line(&mut line).is_ok_and(|n| n > 0) {
        return;
    }
    let _ = heard.send(());
    let lines = [
        to_line(&ClientMessage::Attach { since: 0 }),
        to_line(&ClientMessage::Kill),
    ]
    .concat();
    if (&conn).write_all(&lines).is_err() {
        return;
    }
    // Read up to the exit, so the host can stop at once.
    loop {
        line.clear();
        if !reader.read_line(&mut line).is_ok_and(|n| n > 0) {
            return;
        }
        if matches!(parse_host_line(&line), Ok(HostMessage::Exit { .. })) {
            let _ = heard.send(());
            return;
        }
    }
}

/// Waits until `done`; gives up with a message, as a panic in a `Drop` would abort the test run.
fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + END;
    while !done() {
        if Instant::now() > deadline {
            eprintln!("timed out: {what}");
            return;
        }
        thread::yield_now();
    }
}
