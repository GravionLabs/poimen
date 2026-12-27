# Server state and logs

Read before you touch `server.json`, its backup or the server and host logs.

- `server.json` is written on every change and before a `server.shutdown` that keeps the terminals.
  After that write the server is `stopped` and never writes again, so it cannot undo what the next server does.
- `tab.*` and `space.changed` events are published under the same lock as the terminal change.
- A save is synced and keeps `server.json.bak`.
  The backup is a hard link (a copy where links fail) and the new file is renamed over `server.json`, so a process that reads `server.json` meanwhile (the schedule tests' runner copies it) never finds it missing; moving it aside first left such a gap.
  A load falls back to the backup, sets a damaged file aside, and refuses a newer `version` instead of dropping what it does not know.
  A read error says nothing about the content (permissions, too many open files, a network home not there yet), so it refuses the start instead of setting a good file aside or starting empty; the backup is read before a damaged file is moved, so a refusal leaves both as they were.
- An entry that does not parse costs only itself (grants: all of them, since a part could be wider than what was given).
  The file is then copied aside, not moved: a start that fails before its first save would otherwise fall back to the older backup.
  A terminal whose space was dropped keeps a bare space under the same id, because adoption kills the process of a terminal without a space.
- The previews of triggered gh-aw runs are files of their own, one per run, so a damaged one costs one preview and `server.json` stays small.
  They can lead to writes on GitHub, so reading fails closed, also on a field this version does not know: add one only with a new format version.
  A run whose end was not noted (reboot) ages from its last write, which is never later than the end.
- Every runtime message of the server goes to `server.log` through `Shared::log`, not `eprintln!`, so that it also reaches the log file.
  Usage errors of the CLI stay on stderr.
- A panic message can quote data (a string slice out of bounds quotes the string), so the panic line cuts it; do not add more of the panic (backtrace, payload of another type) to it.
- Threads of a server outlive its `server.shutdown` (sweepers, the relay client, connections), and tests remove the directory right after it.
  So a new writer below the state directory takes `sealed::writing` for the whole write, or it can bring a removed directory back (`create_dir_all`, then the test process exits: a directory left in `/tmp`, sometimes empty).
- A host's log is removed when its terminal exits and kept when the host vanished.
- `poimen-server report` never fails its caller (hooks run it); only a usage error exits non-zero.
- `agents.log` appends under a lock of its own: `log::append` alone lets two threads rotate a full log twice (the second move replaces the full `.1` with an almost empty one) or mix their lines.
- A yes to a grant request that a task polls is logged when `take` makes the grant, not at the answer: only then are the id in use and the end known.
  Whatever drops such a yes unused (withdraw, sweep, shutdown) writes the line instead.
