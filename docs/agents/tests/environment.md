# Test directories and processes

Notes follow the rules in `docs/agents-md-refs/notes.md`.

## Test directories

`pnpm gate test-dirs <command>` (from another directory: `node <path>/scripts/gate.mjs test-dirs`) is the check that a run leaves none behind; `pnpm check:changed` runs the Rust tests through it.
It gives the command a base directory of its own, `/tmp/pgate-<pid>-<random>` (`TMPDIR`, and `TEST_TMPDIR` for the directories that hold sockets), so gates that run at the same time do not count each other's.
On Unix a set `TEST_TMPDIR` takes the place of `/tmp`; the base adds up to 21 bytes to it, so for `test-dirs` it may have 19 bytes, else the tests refuse the base as too long.
Every directory left in the base fails the run and is named; a base left by a killed run is removed by the next one.
The `test-temp-dirs` ratchet below reads only the source and cannot see a directory that a late write brings back.
A test that needs a short base of its own takes `test_tmpdir::base()`, not a literal `/tmp`, or the check does not see it.

A test that needs a directory under `temp_dir()` creates it with `tempfile::TempDir` (a dev-dependency) and keeps the guard in a variable for as long as it uses the path: the directory is removed when the guard drops, also when the test panics.
A helper returns the guard with the path (`(TempDir, PathBuf)`) or a small wrapper (`TestDir` in `src-tauri/crates/poimen-core/src/test_dir.rs` and `src-tauri/src/test_dir.rs`).
Do not take the guard as a temporary (`Tracker::new(&helper())` followed by more calls): the directory is gone at the end of the statement.

An integration test with a server or a PTY host uses `ServerDir` (`src-tauri/test-support/server_dir.rs`, included with `#[path]`): `dir.serve(server)` serves it, or `dir.watch(&socket)` registers a server the test starts itself.
On drop the guard shuts every such server down with its terminals, waits until it is done, kills the PTY hosts a server left running and then removes the directory.
A server takes its `Config` from `dir.config()` (`server_dir::config_in(&path)` for another directory), and the test names only what differs: `let config = Config { home: Some(home), ..dir.config() };`, then `dir.serve(Server::bind(config.clone()).unwrap())` and `Client::new(&config.socket)`.
The `test-server-config` ratchet counts the server configs a test writes without such a `..` base; its baseline names the files that are not converted yet and only shrinks.
A `TempDir` alone is not enough there: `serve()` runs on a detached thread that writes `server.json` and `server.log` and so brings the removed directory back (#1479).
A server test passes its fakes as `Dependencies` to `Server::bind_with` (after a restart `ServerDir::bind_after_restart_with`), so the server never runs with the real ones.
What a test changes while the server runs is a fake that can change (a clock that reads an `AtomicU64`), not a setter on `Server`.

A directory for a socket (`ServerDir::new`, `TestDir::for_socket`, `temp_socket`) lies on Unix in `test_tmpdir::base()` (`src-tauri/test-support/test_tmpdir.rs`): the directory `TEST_TMPDIR` names when it is set and not empty, else `/tmp`.
Not `TMPDIR`: a socket path must stay under the `sun_path` limit of macOS, so `TEST_TMPDIR` takes an existing directory by an absolute path of at most 40 bytes, and anything else ends the test with the reason.
It is for a machine where the tests need a directory of their own, such as a Mac whose virus scanner can leave out one directory but not all of `/tmp`.
The sandbox test keeps its own choice on Linux (`XDG_RUNTIME_DIR`, else `/dev/shm`): its socket must lie outside what the profile writes.
`cargo nextest` and `pnpm check:changed` pass the variable on; `test-dirs` replaces it with its base (above).
A server test that creates spaces from the user config (schedules, for one) gives it a layout: the built-in layout starts the real `claude` of the machine, which also leaves directories behind.

A directory made by hand (`temp_dir().join(..)` and `create_dir_all`) stays when nothing removes it, and a removal at the end of the test does not run when an assertion fails.
On Linux `/tmp` is often a tmpfs with a fixed number of inodes: it ran out at about a million leftover files and the desktop stopped (icons gone, apps frozen).
The `test-temp-dirs` ratchet (`pnpm ratchets`) fails for a path of the test's own (`temp_dir().join(..)`), in integration tests and in unit tests, whatever else the file has.
It also fails for a Rust test file that creates files under `temp_dir()` and has no `TempDir`, `TestDir`, `ServerDir`, `tempdir(` or `remove_dir_all`.
In a unit test it reads from the first `#[cfg(test)]` that is not a `use` or a `mod x;`, so production code is not flagged.
Its baseline (`scripts/ratchets/baselines/test-temp-dirs.json`) lists the files of `poimen-server`, `poimen-console` and `poimen-client` that are not converted yet (#1594); it only shrinks.

## Processes a test starts

A test starts a process with `test_env::command` or `test_env::probe` and a PTY host with `server_dir::pty_host` (`src-tauri/test-support/`).
The process then has no `POIMEN_*` or `HERDR_*` variable of the run (in a poimen terminal they point at the live server) and a temporary `HOME`.
The `test-command` ratchet rejects a direct `Command::new`, `gui_path::command` or `CommandBuilder::new` in a test.
Not covered: code that runs inside the test process, an in-process server included, still reads the environment of the run.

## Records of sandboxes

`sandbox_roots::load` finds nothing in a test, by the feature `empty-sandbox-records` of `poimen-core`: the developer's own sandboxes may write the temp directory, and git would then refuse the repositories of the tests.
A test about a sandbox writes records to a directory of its own and passes what `load_from` reads there.
The feature is also in the programs `cargo nextest run` leaves in `target/debug`, so build them again (`cargo build`, `cargo run`) before you use one with a real sandbox.
