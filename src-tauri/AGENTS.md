# Rust (`src-tauri`)

- A test passes the socket, the home and the state directory to the code it calls in its own process and lets none of it read them from the environment: a test run in a poimen terminal inherits `POIMEN_SOCKET` and the user's home, which point at the running server.
- A change of the shape of `config.json` adds a full fixture, named by the version that brings it, to `src-tauri/tests/fixtures/settings/`; never edit a fixture that is there.
- A new key of `config.json` that names this machine (a trust, a path) goes into `PER_MACHINE` (`src-tauri/src/settings_transfer.rs`), or an export carries it to another machine.
- A name or path that a stable and an rc installation on one machine could share (a socket, a file, a unit, a marker in a file of the user) goes through `Channel::named`.
- Never write a token, a key or a request header to a log or an error text.
