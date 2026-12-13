# Connections

Read before you touch machine settings, the ssh connection, reconnect, connection sharing or failure hints.

## Decisions

- [ADR 0008](../../adr/0008-remote-machines-over-ssh.md): remote machines over `poimen-server stdio` through SSH, no open port, no stored secret.

## Connection

- One ssh process per connection, with `BatchMode=yes`: poimen never asks for a password.
- The app never starts or stops a remote server.
- While a machine is not `connected` nothing is sent, and reads and writes of an earlier session fail instead of being replayed.
  A drop closes poimen's own connections only, never a remote terminal.
- A machine with another protocol is `incompatible`: no requests, retried only on demand.
- Besides the backoff, a reconnect runs after sleep (a gap in wall-clock ticks) and when the default route changes; a half-open connection ends only through ssh's keep-alive.
- An unchanged machine keeps its connection when the settings change.
- Only the `Host` names of `~/.ssh/config` are read, as suggestions.
- For an offline machine poimen maps ssh's error to a sentence and a command; it only shows the command.

## Connection sharing

- The control sockets are in a per-user directory of mode `700`; a wrong owner or mode turns the reuse off with a warning.
  The uid is read from a probe file, because the code base forbids `unsafe`.
- A `ControlMaster` or `ControlPath` of the user's ssh config wins, and nothing is added.
  `ssh -G` prints `false` both for unset and for an explicit `no`, so an explicit `no` without a `ControlPath` still gets the reuse.
- A stale socket is removed before a connect; an install step that fails on one removes it and runs once more.
- Windows gets no sharing.
- Tests never run ssh.
