# Workers: who started whom, start rules and cleanup

Read before you touch a start by `poimen mcp`, the worktree or cross-space start rule, worker rows or the cleanup of worktrees.

- A starter in another space, or a start cycle, is not nested in the sidebar; the TUI does not nest rows at all.
- A covered start follows its grant first, then the worktree rule, else the per-call question.
- A server without a home reads the worktree rule as `ask`, which is why tests without a home keep asking.
  Cross-space starts ask too unless the setting is exactly `"allow"`.
- Every start registers its terminal with the server, so a worker's own starts count against the limit of the first starter.
  A shell started in another space is owned by its starter but not counted.
- The cleanup follows the status events as they are published, so a `done` is seen even when the terminal closes at once.
  Lock order: the server's `inner`, then the state of the finished records.
- The cleanup keeps the worktree on every doubt.
- Focus and mouse reports do not count as typing into a worker's terminal.
- The verify of a report takes the command and the trust of the main checkout, so a worker cannot weaken its own check.
- Nothing is verified where a sandboxed process could write: the trust is in the command, not in the files it starts.
- The returns of a failed verify are counted per dispatch: a new prompt is new work with its own two tries, and a second report on the same one must not reset the count, or a command that never passes would loop the agent.
- A timeout counts as a failure: the work is not verified either way, and a change that makes the tests hang is one the agent can fix.
- The line of a return is one line: a typed newline could submit a part of it early, as a prompt without the mark that its output is data.
- A passed verify closes its terminal, so it does not hold the cleanup of a finished worktree; a failed one, and one asked for with `terminal.verify`, does until its tab is closed.
- The deadlines of verify terminals whose reporter was closed are kept in memory only, and a reporter that exited is not listed after a restart: such a verify then ends by itself or by hand.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0041](../../adr/0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md): "Worktree starts", "Starts in another space" and "Cleanup of finished worktrees".
