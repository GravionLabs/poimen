# Agent guides and skills

Read before you touch the agent guides, `poimen skills` or the skills served over MCP.

- The guides are compiled into the binary and are the one source for `poimen skills get` and the MCP skill, so the text always matches the tools of that version.
  `poimen skills` needs no server.
- `skills install` writes only stubs that point at `poimen skills get`, and the app's Settings button shares that logic.
  It never replaces or removes a file the user changed.
- A new guide is listed in the console and in `poimen-core` (a test keeps the two equal).
- Skills over MCP are off unless `mcp.skills` is `true`, until harnesses load them.
  No file of a project or the user is served: an untrusted project must not reach an agent's instructions through poimen.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0021](../../adr/0021-mcp-2026-07-28-and-its-extensions.md): MCP `2026-07-28`: tasks, events and skills, opt-in.
