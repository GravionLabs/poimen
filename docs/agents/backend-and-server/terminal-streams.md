# Terminal streams

- The snapshot and the raw bytes are handed over under one lock per terminal, so no byte is lost or repeated.
- A client with a full queue never blocks the PTY.
  The controller is detached; an observer is marked lagging, its records are dropped and it then gets a fresh snapshot.
- A short batch right after an input skips the coalescing wait, so that echo is not delayed.
- The colors for the server's answers to terminal queries come from the app (`server.set_colors`), which pushes them again after `ensure_backend`.
- The grid tracks the kitty keyboard flags and OSC 8 links, so that the snapshot restores them.
  A linked blank cell is not trimmed.
- After a controller attach on the alternate screen the server resizes the PTY (not the grid) one row off and back, so that a full-screen program repaints.
- A terminal with a prompt draft is not hibernated (`terminal.set_draft`, kept per client and removed on detach).

## PTY byte path

- A slow reader must stall the PTY reader, never lose the client.
  A remaining loss (an older host, a host without a server) is logged in `server.log` as `output lost`.
- Binary frames are a no-go: they would remove at most about 5 percent of server and host CPU of a flood, and throughput is far above the output of an agent session (`docs/measurements/pty-byte-path.md`).
  Reopen the question when a profile with symbols shows a base64 and JSON share of the server above what the owner accepts.

## Decisions

- [ADR 0014](../../adr/0014-hibernate-idle-agents.md)
