# MCP read tools

Read before you touch a read tool, a wait or the reading of run files.

- Read tools need no confirmation for any space, and they never send input or take control of a terminal.
- A resource value is left out where the server does not report it, never sent as zero.
- `list_runs`, `get_events` and the `runs` of `wait_any` are not server requests: `poimen mcp` reads the run files itself.
  It uses the `AGENT_EVENTS_DIR` of its own process, which in a poimen terminal is the server's.
- A wait subscribes to events and watches the event directories before it reads any state, so no change is missed, and it never polls the server.
- A `done` whose verify is pending is not final for a wait: the verify starts with the report, so the lead would take a `succeeded` for checked while the check still runs.
  The report stays unread until the verify ends, so the server still types the line with its result.
- The legacy `<common-dir>/.agents/events` of a repository is still read; remove that from agent-events 0.4.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0012](../../adr/0012-mcp-server-for-agent-sessions.md): MCP server `poimen mcp`.
- [ADR 0041](../../adr/0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md): "`wait_any`".
