# Backend, server and protocol

poimen-server, its protocol, the client, the PTY host and the app's backend that talks to them.
Notes follow the rule in `AGENTS.md`, Areas.
Read the topic file before you touch its topic.

- `backend-and-server/app-backend.md`: before you touch the `Backend` trait, `poimen_backend.rs`, a Tauri command or the start and restart of the server.
- `backend-and-server/crates.md`: before you move code between the crates, add a path that two installations could share or touch `poimen-relay`.
- `backend-and-server/pty-host.md`: before you touch `poimen-pty-host`, the host connection or how the host is shipped.
- `backend-and-server/terminal-streams.md`: before you touch `terminal.attach`, the emulator, snapshots, coalescing or prompt drafts.
- `backend-and-server/persistence-and-logs.md`: before you touch `server.json` or the server and host logs.
- `backend-and-server/history.md`: before you touch the history log, the rebuild, ended terminals or their resume.
- `backend-and-server/resources.md`: before you touch the resource readings of a terminal or keep awake.
- `backend-and-server/schedules.md`: before you touch schedules or schedule alerts.
- `backend-and-server/grants.md`: before you touch write grants or confirmation questions.
- `backend-and-server/limits.md`: before you touch limit readings or the start gate.
- `backend-and-server/compatibility.md`: before you change the protocol, the host protocol or what a server update must keep.
- `backend-and-server/pty-byte-path.md`: before you change the encoding, buffering or backpressure of PTY output.

## Decisions

Read the ADRs that bind your change before you make it; the topic files name those of one topic.

- [ADR 0003](../adr/0003-own-terminal-backend-without-herdr.md): own backend `poimen-server`, the only one; agent status from hooks.
- [ADR 0006](../adr/0006-poimen-console-with-herdr-scope.md): one `poimen` binary (TUI and CLI), tabs and splits owned by the server, shared code in `poimen-core`.
- [ADR 0009](../adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md): a stable `poimen-pty-host` per terminal; an update or crash of the server keeps terminals.
