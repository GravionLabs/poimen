# PTY host

Read before you touch `poimen-pty-host`, the server's side of the host connection or how the host binary is shipped.

- The host only holds the PTY and the child; it never interprets output.
  Keep it small on purpose: it is not updated with the server.
- With systemd each new host gets a transient scope of its own: `systemd-oomd` kills a whole cgroup, and hosts that shared the server's scope all died with one terminal's build, the server too.
  `systemd-run` rather than D-Bus `StartTransientUnit`: it execs into the host, so pipes and pid stay, it needs no D-Bus client, and the host is never in the server's scope.
  The low weights (`terminalPriority`) keep the desktop usable while agents compile; they act only under contention, so there are no hard limits.
  Only a server below `user@<uid>.service` does this: in an SSH session scope the hosts stay with the server, because without lingering the user manager stops with the last session and would end them.
  A host that is already running is never moved.
- A missing host binary fails `terminal.create` with `spawn_failed`; there is never an in-process PTY.
- A host starts without the server's `inner` lock, because one slow start stopped the input of every terminal.
  Whatever was read under the lock before a start is stale after it (the space, tab or split target may be closed), so check it again.
  Nobody reads a new host before its terminal is listed: an exit reported earlier would find no terminal and be lost.
  A shutdown and the removal of a worktree wait for the starts that run, or they would miss a terminal about to be listed.
- On `kill`, the orphan timeout and the child's exit the host ends the whole process tree (Unix: the child's session; Windows: a job object).
  That Unix code is the crate's only `unsafe`.
- At adoption only a `hello` that did not come in time means "late": every other failure means the host is gone, and its terminal is dropped unless its history log can restore it (see `history.md`).
  A late one is tried again, because a loaded machine needs more than one try's time (200 hosts took 17.5 s) and a host taken for gone runs on unseen until its orphan timeout.
- A closed terminal's late host is killed only once it answers: a `kill` sent before can be lost, because the host's next connection replaces the one that carried it.
  A replayed ring is not answered again for terminal queries.
- The sidecar build, `externalBin`, the SSH server archive and the per-version staging ship the host beside the server.
  Where a copy is staged (Windows, AppImage), old versions are removed only when no process runs from them, so a running host never loses its binary.
  macOS and the Linux packages run the installed file.
- ConPTY is created in pass-through mode by the vendored `src-tauri/vendor/portable-pty` (see its `POIMEN.md`).
  A test in `poimen-pty-host/tests/it/host.rs` checks this in the CI `windows` job.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0009](../../adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md): a stable `poimen-pty-host` per terminal.
