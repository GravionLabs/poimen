# Open in editor and terminal history

Read before you touch "Open in Editor" or the `terminalHistory` setting.

## Open in editor

- Without `editor`, the first preset on the login shell's `PATH` is used.
- The editor runs without a shell, each element one argument, and is reaped on a thread.
- A space of a machine opens over SSH, which only `vscode` and `zed` can do, so another preset or an argv template is an error that says so.
- The sidebar probes on each space menu open and disables the entry with the error as the reason.
- The setting is read from the file at each call, not part of `get_settings`.

## Terminal history

- The server rereads the setting at most every 2 s and applies it without a restart.
- Off writes nothing and keeps existing logs until their terminal closes; the log shows a hole where output was skipped.
- A new limit counts from the next write.
- The UI states that terminal output is stored on disk.
- There is deliberately no project-file key.
- The log itself: [`backend-and-server/history.md`](../backend-and-server/history.md).

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0015](../../adr/0015-terminal-history-log-on-disk.md): terminal history log on disk.
