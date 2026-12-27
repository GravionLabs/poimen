# Grants, lead runs and orchestration tools

Read before you touch `request_grant`, `revoke_grant`, `record_run`, `read_run`, `grant_lost` or add an orchestration tool.

- The description of each orchestration tool names its use and its neighbors.
  When you add or change one, update the tool tables and "Orchestrating across repositories" in `site/guide/mcp.md`.
- A tool that always asks is refused in the request and also skipped by `agent.grant_check`, not by the restore: dropping a stored grant of an earlier version would take its other tools from a running lead.
- A covered worktree start is trusted only from a server of `GRANT_WORKTREE_PROTOCOL` or newer, else it asks.
- A reused worktree stays covered only when something is open on it and all of that is in granted spaces.
  One the user opened, or one with nothing open, asks per call.
- In a `member` record the member's repository is `target` and its run is `deliver_run`, because `repository` and `run` already name where the lead run lives.
- A grant the lead run records but the server no longer knows refuses with `grant_lost` instead of asking, and raises one attention on the lead run.
  The refusal stands even when that attention cannot be written.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0041](../../adr/0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md): "The scoped grant", "Lead runs" and "`wait_any`".
