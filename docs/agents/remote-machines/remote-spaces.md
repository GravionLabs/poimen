# Remote spaces

Read before you touch actions on remote spaces, their ids, events, runs, or pasted and dropped files.

## Ids and actions

- Ids of a machine are qualified `<machine>::<id>`; a command with such an id never reaches the local backend, and returned ids are qualified again.
- `snapshot`, `tree` and every space command stay local; only the aggregated view (waiting, notifications, badge, tab bar) includes remote agents.
- A machine that is not connected keeps its last snapshot with status `unknown`, and its actions are disabled with the reason.
- Tauri event names allow no `.`, so server events are renamed (`machine:event`).

## Transcripts and runs

- Transcripts (Flow, Output) of a remote pane are not read: the files are on the machine and the server has no request for them.
- The machine's server reads its own event directory and attributes a run to a repository by `origin`.
- A reconnect replays `run.events`; the reducer drops a `seq` it folded already.
- The `poimen mcp` run tools read the files of the machine they run on, and `poimen --machine` refuses `mcp`: to follow a run of another machine from an agent, run the agent there.
- "Deliver milestone…" is for local repositories only.

## Pasted and dropped files

- Every local file is checked before the first is sent (images only, size limited), and any failure answers no path.
- A pasted image is saved locally first, so its limits apply.
- The returned paths are quoted for a POSIX shell.
- A server too old for file writes is refused with an update hint.
