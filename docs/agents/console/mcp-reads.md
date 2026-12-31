# MCP read tools

- Read tools need no confirmation for any space, and they never send input or take control of a terminal.
- A resource value is left out where the server does not report it, never sent as zero.
- `list_runs`, `get_events` and the `runs` of `wait_any` are not server requests: `poimen mcp` reads the run files itself.
  It uses the `AGENT_EVENTS_DIR` of its own process, which in a poimen terminal is the server's.
- A `done` whose verify is pending is not final for a wait: the verify starts with the report, so the lead would take a `succeeded` for checked while the check still runs.

## Decisions

- [ADR 0012](../../adr/0012-mcp-server-for-agent-sessions.md)
- [ADR 0041](../../adr/0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md): "`wait_any`".
