# Test directories and processes

## Test directories

`pnpm gate test-dirs <command>` (from another directory: `node <path>/scripts/gate.mjs test-dirs`) is the check that a run leaves none behind; `pnpm check:changed` runs the Rust tests through it.
On Unix a set `TEST_TMPDIR` takes the place of `/tmp`; `test-dirs` adds up to 21 bytes to it, so there it may have 19 bytes, else the tests refuse the base as too long.
A test that needs a short base of its own takes `test_tmpdir::base()`, not a literal `/tmp`, or the check does not see it.

Do not take the guard of a test directory (`tempfile::TempDir`, `TestDir`) as a temporary (`Tracker::new(&helper())` followed by more calls): the directory is gone at the end of the statement.

A `TempDir` alone is not enough for a test with a server or a PTY host: `serve()` runs on a detached thread that writes `server.json` and `server.log` and so brings the removed directory back, which is why `ServerDir` (`src-tauri/test-support/server_dir.rs`) ends the servers first.
A server test passes its fakes as `Dependencies` to `Server::bind_with` (after a restart `ServerDir::bind_after_restart_with`), so the server never runs with the real ones.
What a test changes while the server runs is a fake that can change (a clock that reads an `AtomicU64`), not a setter on `Server`.

A directory for a socket (`ServerDir::new`, `TestDir::for_socket`, `temp_socket`) lies on Unix in `test_tmpdir::base()` (`src-tauri/test-support/test_tmpdir.rs`): the directory `TEST_TMPDIR` names when it is set and not empty, else `/tmp`.
Not `TMPDIR`: a socket path must stay under the `sun_path` limit of macOS, so `TEST_TMPDIR` takes an existing directory by an absolute path of at most 40 bytes, and anything else ends the test with the reason.
It is for a machine where the tests need a directory of their own, such as a Mac whose virus scanner can leave out one directory but not all of `/tmp`.
The sandbox test keeps its own choice on Linux (`XDG_RUNTIME_DIR`, else `/dev/shm`): its socket must lie outside what the profile writes.
`cargo nextest` and `pnpm check:changed` pass the variable on; `test-dirs` replaces it with a base of its own.
A server test that creates spaces from the user config (schedules, for one) gives it a layout: the built-in layout starts the real `claude` of the machine, which also leaves directories behind.

## Processes a test starts

`test_env::command`, `test_env::probe` and `server_dir::pty_host` (`src-tauri/test-support/`) cover the process they start.
Not covered: code that runs inside the test process, an in-process server included, still reads the environment of the run.

## Records of sandboxes

`sandbox_roots::load` finds nothing in a test, by the feature `empty-sandbox-records` of `poimen-core`: the developer's own sandboxes may write the temp directory, and git would then refuse the repositories of the tests.
A test about a sandbox writes records to a directory of its own and passes what `load_from` reads there.
The feature is also in the programs `cargo nextest run` leaves in `target/debug`, so build them again (`cargo build`, `cargo run`) before you use one with a real sandbox.
