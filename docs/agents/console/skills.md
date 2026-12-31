# Agent guides and skills

- The guides are compiled into the binary and are the one source for `poimen skills get` and the MCP skill, so the text always matches the tools of that version.
  `poimen skills` needs no server.
- `skills install` writes only stubs that point at `poimen skills get`, and the app's Settings button shares that logic.
  It never replaces or removes a file the user changed.

## Decisions

- [ADR 0021](../../adr/0021-mcp-2026-07-28-and-its-extensions.md)
