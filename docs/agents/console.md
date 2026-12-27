# Console (`poimen` TUI and CLI)

`poimen-console`: the one `poimen` binary with the CLI, the TUI, `poimen attach` and the MCP server `poimen mcp`, all clients of `poimen-server`.
Notes follow the rules in `docs/agents-md-refs/notes.md`.
Read the topic file before you touch its topic.

- `console/cli.md`: before you touch a CLI command, `poimen attach`, the server start, `integration`, `doctor`, `limits` or `--machine`.
- `console/session-run.md`: before you touch `poimen session run` or the session operation in `poimen-client`.
- `console/tui.md`: before you touch the TUI: keys, mouse, sidebar, palette, attention or config reload.
- `console/skills.md`: before you touch the agent guides, `poimen skills` or the skills served over MCP.
- `console/mcp-protocol.md`: before you touch the MCP revisions, tasks or events.
- `console/mcp-reads.md`: before you touch a read tool, a wait or the reading of run files.
- `console/mcp-writes.md`: before you touch a write tool, a start or prompt of an agent or `report_done`.
- `console/mcp-grants.md`: before you touch grants, lead runs or add an orchestration tool.

## Decisions

Read the ADRs that bind your change before you make it; the topic files name those of one topic.

- [ADR 0042](../adr/0042-own-backend-one-poimen-binary-and-built-in-github-views-and-harnesses.md): one `poimen` binary (TUI and CLI), tabs and splits owned by the server, shared code in `poimen-core`.
- [ADR 0012](../adr/0012-mcp-server-for-agent-sessions.md): MCP server `poimen mcp`; writes outside the caller's space need a confirmation.
