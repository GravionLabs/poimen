# Test directories and processes

Notes follow the rule in `AGENTS.md`, Areas.

## Test directories

`pnpm gate test-dirs <command>` (from another directory: `node <path>/scripts/gate.mjs test-dirs`) is the check that a run leaves none behind; `pnpm check:changed` runs the Rust tests through it.
It gives the command a base directory of its own, `/tmp/pgate-<pid>-<random>` (`TMPDIR`, and `POIMEN_TEST_TMP` for the directories that hold sockets), so gates that run at the same time do not count each other's.
Every directory left in the base fails the run and is named; a base left by a killed run is removed by the next one.
The `test-temp-dirs` ratchet below reads only the source and cannot see a directory that a late write brings back.
A test that needs a short base of its own takes `server_dir::short_base()`, not a literal `/tmp`, or the check does not see it.

A test that needs a directory under `temp_dir()` creates it with `tempfile::TempDir` (a dev-dependency) and keeps the guard in a variable for as long as it uses the path: the directory is removed when the guard drops, also when the test panics.
A helper returns the guard with the path (`(TempDir, PathBuf)`) or a small wrapper (`TestDir` in `src-tauri/crates/poimen-core/src/test_dir.rs` and `src-tauri/src/test_dir.rs`).
Do not take the guard as a temporary (`Tracker::new(&helper())` followed by more calls): the directory is gone at the end of the statement.

An integration test with a server or a PTY host uses `ServerDir` (`src-tauri/test-support/server_dir.rs`, included with `#[path]`): `dir.serve(server)` serves it, or `dir.watch(&socket)` registers a server the test starts itself.
On drop the guard shuts every such server down with its terminals, waits until it is done, kills the PTY hosts a server left running and then removes the directory.
A `TempDir` alone is not enough there: `serve()` runs on a detached thread that writes `server.json` and `server.log` and so brings the removed directory back (#1479).
`ServerDir::new` uses `short_base()` (`/tmp` on Unix, not `TMPDIR`): a socket path below it must stay under the `sun_path` limit of macOS (`ServerDir::new_in` takes another base).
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
