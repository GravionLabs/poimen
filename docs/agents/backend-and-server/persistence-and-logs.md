# Server state and logs

Read before you touch `server.json`, its backup or the server and host logs.

- `server.json` is written on every change and before a `server.shutdown` that keeps the terminals.
  After that write the server is `stopped` and never writes again, so it cannot undo what the next server does.
- `tab.*` and `space.changed` events are published under the same lock as the terminal change.
- A save is synced and keeps `server.json.bak`.
  A load falls back to the backup, sets an unreadable file aside, and refuses a newer `version` instead of dropping what it does not know.
- Every runtime message of the server goes to `server.log` through `Shared::log`, not `eprintln!`, so that it also reaches the log file.
  Usage errors of the CLI stay on stderr.
- A host's log is removed when its terminal exits and kept when the host vanished.
- `poimen-server report` never fails its caller (hooks run it); only a usage error exits non-zero.
