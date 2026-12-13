# Terminal streams

Read before you touch `terminal.attach`, the emulator grid, snapshots, output coalescing or prompt drafts.

- The snapshot and the raw bytes are handed over under one lock per terminal, so no byte is lost or repeated.
- A client with a full queue never blocks the PTY.
  The controller is detached; an observer is marked lagging, its records are dropped and it then gets a fresh snapshot.
- A short batch right after an input skips the coalescing wait, so that echo is not delayed.
- The server answers terminal queries (colors, DSR, DA) only while no controller is attached, because xterm.js answers otherwise.
  The colors for these answers come from the app (`server.set_colors`), which pushes them again after `ensure_backend`.
- The grid tracks the kitty keyboard flags and OSC 8 links, so that the snapshot restores them.
  A linked blank cell is not trimmed.
- After a controller attach on the alternate screen the server resizes the PTY (not the grid) one row off and back, so that a full-screen program repaints.
- A terminal with a prompt draft is not hibernated (`terminal.set_draft`, kept per client and removed on detach).
  The app tells every stream of a draft again, also one opened later by a reattach or a mode change.
  It needed no `PROTOCOL_VERSION` step: an older server answers `unknown_method` and the app ignores it.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0014](../../adr/0014-hibernate-idle-agents.md): hibernate idle agents, off by default.
