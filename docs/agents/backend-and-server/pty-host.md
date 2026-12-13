# PTY host

Read before you touch `poimen-pty-host`, the server's side of the host connection or how the host binary is shipped.

- The host only holds the PTY and the child; it never interprets output.
  Keep it small on purpose: it is not updated with the server.
- A missing host binary fails `terminal.create` with `spawn_failed`; there is never an in-process PTY.
- On `kill`, the orphan timeout and the child's exit the host ends the whole process tree (Unix: the child's session; Windows: a job object).
  That Unix code is the crate's only `unsafe`.
- A host that does not answer at adoption is dropped, unless its history log can restore it (see `history.md`).
  A replayed ring is not answered again for terminal queries.
- The sidecar build, `externalBin`, the SSH server archive and the per-version staging ship the host beside the server.
  Where a copy is staged (Windows, AppImage), old versions are removed only when no process runs from them, so a running host never loses its binary.
  macOS and the Linux packages run the installed file.
- ConPTY is created in pass-through mode by the vendored `src-tauri/vendor/portable-pty` (see its `POIMEN.md`).
  A test in `poimen-pty-host/tests/host.rs` checks this in the CI `windows` job.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0009](../../adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md): a stable `poimen-pty-host` per terminal.
