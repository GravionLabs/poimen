# Connections

Read before you touch machine settings, the ssh connection, reconnect, connection sharing, failure hints or the relay client.

## Decisions

- [ADR 0008](../../adr/0008-remote-machines-over-ssh.md): remote machines over `poimen-server stdio` through SSH, no open port, no stored secret.
- [ADR 0037](../../adr/0037-phone-app-and-relay.md): paired phones through a self-hosted relay, end to end with Noise.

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

## Relay client

- The server connects to the relay only while `relay.url` is set and a device is paired or a pairing offer is open; the setting is read every 2 s, and a config that does not parse (half-edited) keeps the running connection.
- `ws://` is allowed to loopback only: the access token goes in the first message.
- The relay asks for an Ed25519 proof, the sessions use x25519: the Ed25519 key is derived from `server-key`, so the server keeps one secret and the machine id lives as long as that key.
- A setting change stops the old connection and awaits its end before the next starts; the relay would otherwise log a takeover and the two would replace each other.
- The bridge to `serve_requests` is an in-memory `Conn` pair, not a local socket pair: on Windows a named pipe's shutdown does nothing, and the bridge's reading thread holds its own handle, so a closed device stream would keep its server connection, threads and event subscription for the life of the server.
- The relay client's thread holds the server only while connected, so it checks `stopped` and `shutting_down` on every poll; without that an old server replaced by an update would take its relay id back.
