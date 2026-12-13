# Token totals

Read before you touch the token totals of panes, spaces, runs or Flow nodes.

- Claude Code writes several lines per assistant message: count each message id once, and the last line wins.
  Totals include the subagent files.
- A failed watch keeps the last samples of its terminal, so an offline machine keeps its numbers.
- The tokens of a run are summed only for `host["poimen.terminal"]`, between the run's start and its last event.
  There is no `paneOf` fallback: it may pick another agent pane of the repository.
- The Copilot log has no usage per message, so Flow nodes hide the token row for it.
