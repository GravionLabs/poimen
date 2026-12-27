# Terminal history, ended terminals and resume

Read before you touch the history log, the rebuild after a restart, ended terminals or their resume.

- Only live output is logged, not the replay of an adopted host's ring, except where the log lacks it.
- A log always starts at a checkpoint, so eviction cuts only at one.
  The log can stay above its cap when the only checkpoint is far back.
- The host `seq` in the log tells a rebuild which ring records are already in the grid, so a gap for those leaves no marker.
- A dropped history record leaves a hole record; a log with a hole after the chosen checkpoint is not used.
- A host that is gone, whose space exists and whose log rebuilds, becomes a read-only ended terminal; a late one shows the log's grid until it answers or the tries end.
  It keeps the old host endpoint, so that every later restart finds the log.
- A resume reuses the terminal id with a new host, which counts records from 1; the checkpoint written then covers record 0, so the log goes on.
- The new shell of a resume starts with the terminal modes off: the log restores those of the agent that was killed, and its mouse reports were typed in front of the resume command.
- After a damaged `server.json` the start removes no log, and new ids start above every log on disk: a new terminal with an old id would replace the log that was kept.
  The next start with a good file sweeps again.
- The last agent session of a terminal is kept after `/clear` and `gone`, so that an ended terminal can still resume it.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0015](../../adr/0015-terminal-history-log-on-disk.md): terminal history log on disk.
- [ADR 0014](../../adr/0014-hibernate-idle-agents.md): a resume types the harness's resume command, as after hibernation.
