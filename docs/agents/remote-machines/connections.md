# Connections

## Decisions

- [ADR 0008](../../adr/0008-remote-machines-over-ssh.md)
- [ADR 0037](../../adr/0037-phone-app-and-relay.md)

## Connection

- One ssh process per connection, with `BatchMode=yes`: poimen never asks for a password.
- The app never starts or stops a remote server.
- A machine with another protocol is `incompatible`: no requests, retried only on demand.
- Besides the backoff, a reconnect runs after sleep (a gap in wall-clock ticks) and when the default route changes; a half-open connection ends only through ssh's keep-alive.
- An unchanged machine keeps its connection when the settings change.
- Only the `Host` names of `~/.ssh/config` are read, as suggestions.
- For an offline machine poimen maps ssh's error to a sentence and a command; it only shows the command.

## Connection sharing

- The uid for the directory of the control sockets is read from a probe file, because the code base forbids `unsafe`.
- `ssh -G` prints `false` both for unset and for an explicit `no`, so an explicit `ControlMaster no` without a `ControlPath` still gets the reuse.
- A stale socket is removed before a connect; an install step that fails on one removes it and runs once more.
- Tests never run ssh.

## Relay client

- `ws://` is allowed to loopback only: the access token goes in the first message.
- Without the wait for the end of the old connection at a setting change, the relay would log a takeover and the two would replace each other.
- The bridge to `serve_requests` is an in-memory `Conn` pair, not a local socket pair: on Windows a named pipe's shutdown does nothing, and the bridge's reading thread holds its own handle, so a closed device stream would keep its server connection, threads and event subscription for the life of the server.
- The relay client's thread holds the server only while connected, so it checks `stopped` and `shutting_down` on every poll; without that an old server replaced by an update would take its relay id back.
