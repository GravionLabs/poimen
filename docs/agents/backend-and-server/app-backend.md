# App backend and server lifecycle

Read before you touch the `Backend` trait, `poimen_backend.rs`, a Tauri command or the start and restart of the server.

- Every command goes through `Arc<dyn Backend>`.
  `PoimenBackend` is the only implementation; the traits stay as the seam the tests use (`backend_fake.rs`).
- `Backend` is the sum of one trait per topic (`backend.rs`): `ServerBackend` (start, stop, version, client), `SpaceBackend` (spaces, layouts, tabs), `TerminalBackend`, `AgentBackend` (agents, sessions, grants) and `StreamBackend` (terminal streams, events).
  A function that needs one topic takes that trait.
- A trait method has a default only when it is built from other methods, never one that refuses.
  `FakeBackend` panics with the method's name for a call it has no answer for.
- A terminal without a leaf in its tab's split tree (exited, or from a server without trees) gets a tab of its own in the snapshot, so none is lost.
- The server builds layouts (`create_space_with_layout`, `apply_layout`), so that it gates the project file behind trust.
- A Tauri command lives in its area or feature module and is listed in `commands/mod.rs`.
  A command missing from that list fails only at run time; `commands/tests.rs` checks the list.
- The server is never stopped by the app, except by a restart or "Quit poimen and stop server" that the user confirmed, and by the automatic restart below.
  A restart passes `keep_terminals`; the quit ends every terminal.
- An older or incompatible server is reported as such; a second server is never started.
- On Linux with systemd the server starts in a `systemd-run --user --scope` unit of its own, so that it does not belong to the unit of the app; a plain child is the fallback.
- A Linux AppImage runs a per-version copy of the server, so its hooks call the stable link (`poimen_server::stage_root`, `prepare`).
- A GUI app does not get the login-shell `PATH`, so `gh`, `node` and the server are searched with `gui_path.rs`.

## A crashed server

The app starts it again once (ADR 0009 amendment, `server_recovery.rs`).

- The `server started` and `server shutting down` lines of `server.log` are how the app tells a crash from a wanted stop: keep their wording, and write the second on every clean end.
- The event watcher's first `poimen.connected` can come before the frontend listens, so a read snapshot counts as a first connection too.

## Automatic restart of an outdated server

The server is restarted without a question only when nothing would be lost (ADR 0009 amendment).

- It is held by a terminal that does not survive a restart, an agent grant, or a connected client that is not the app.
  The last covers a waiting MCP call, a scripted run and the TUI.
- `poimen attach` holds no subscription, so the survey cannot see it, and it ends with the restart.
- It runs at most once per app session (a held result is not an attempt), never on a remote machine, and not while the app holds a prompt draft or a pending grant request or confirmation.
- An incompatible or newer server is never restarted.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0009](../../adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md): an update or crash of the server keeps terminals.
