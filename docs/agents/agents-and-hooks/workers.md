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

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0026](../../adr/0026-worktree-starts-need-no-confirmation.md): a worktree start needs no confirmation once allowed.
- [ADR 0027](../../adr/0027-remove-the-worktrees-of-finished-workers.md): remove the worktrees of finished workers, only those `start_agent` created, never forced.
- [ADR 0034](../../adr/0034-starts-in-another-space-without-asking-behind-a-setting.md): starts in another space without asking, behind a setting.
