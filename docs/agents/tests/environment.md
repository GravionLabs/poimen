# Test directories and processes

## Test directories

`pnpm gate test-dirs <command>` (from another directory: `node <path>/scripts/gate.mjs test-dirs`) is the check that a run leaves none behind; `pnpm check:changed` runs the Rust tests through it.
On Unix a set `TEST_TMPDIR` takes the place of `/tmp`; `test-dirs` adds up to 21 bytes to it, so there it may have 19 bytes, else the tests refuse the base as too long.
A test that needs a short base of its own takes `test_tmpdir::base()`, not a literal `/tmp`, or the check does not see it.

A test that needs a directory under `temp_dir()` creates it with `tempfile::TempDir` (a dev-dependency) and keeps the guard in a variable for as long as it uses the path: the directory is removed when the guard drops, also when the test panics.
A helper returns the guard with the path (`(TempDir, PathBuf)`) or a small wrapper (`TestDir` in `src-tauri/crates/poimen-core/src/test_dir.rs` and `src-tauri/src/test_dir.rs`).
Do not take the guard as a temporary (`Tracker::new(&helper())` followed by more calls): the directory is gone at the end of the statement.

An integration test with a server or a PTY host uses `ServerDir` (`src-tauri/test-support/server_dir.rs`, included with `#[path]`): `dir.serve(server)` serves it, or `dir.watch(&socket)` registers a server the test starts itself.
On drop the guard shuts every such server down with its terminals, waits until it is done, kills the PTY hosts a server left running and then removes the directory.
A server takes its `Config` from `dir.config()` (`server_dir::config_in(&path)` for another directory), and the test names only what differs: `let config = Config { home: Some(home), ..dir.config() };`, then `dir.serve(Server::bind(config.clone()).unwrap())` and `Client::new(&config.socket)`.
A `TempDir` alone is not enough there: `serve()` runs on a detached thread that writes `server.json` and `server.log` and so brings the removed directory back.
A server test passes its fakes as `Dependencies` to `Server::bind_with` (after a restart `ServerDir::bind_after_restart_with`), so the server never runs with the real ones.
What a test changes while the server runs is a fake that can change (a clock that reads an `AtomicU64`), not a setter on `Server`.

A directory for a socket (`ServerDir::new`, `TestDir::for_socket`, `temp_socket`) lies on Unix in `test_tmpdir::base()` (`src-tauri/test-support/test_tmpdir.rs`): the directory `TEST_TMPDIR` names when it is set and not empty, else `/tmp`.
Not `TMPDIR`: a socket path must stay under the `sun_path` limit of macOS, so `TEST_TMPDIR` takes an existing directory by an absolute path of at most 40 bytes, and anything else ends the test with the reason.
It is for a machine where the tests need a directory of their own, such as a Mac whose virus scanner can leave out one directory but not all of `/tmp`.
The sandbox test keeps its own choice on Linux (`XDG_RUNTIME_DIR`, else `/dev/shm`): its socket must lie outside what the profile writes.
`cargo nextest` and `pnpm check:changed` pass the variable on; `test-dirs` replaces it with a base of its own.
A server test that creates spaces from the user config (schedules, for one) gives it a layout: the built-in layout starts the real `claude` of the machine, which also leaves directories behind.

## Processes a test starts

A test starts a process with `test_env::command` or `test_env::probe` and a PTY host with `server_dir::pty_host` (`src-tauri/test-support/`).
The process then has no `POIMEN_*` or `HERDR_*` variable of the run (in a poimen terminal they point at the live server) and a temporary `HOME`.
Not covered: code that runs inside the test process, an in-process server included, still reads the environment of the run.

## Records of sandboxes

`sandbox_roots::load` finds nothing in a test, by the feature `empty-sandbox-records` of `poimen-core`: the developer's own sandboxes may write the temp directory, and git would then refuse the repositories of the tests.
A test about a sandbox writes records to a directory of its own and passes what `load_from` reads there.
The feature is also in the programs `cargo nextest run` leaves in `target/debug`, so build them again (`cargo build`, `cargo run`) before you use one with a real sandbox.
