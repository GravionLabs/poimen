# MCP revisions, tasks and events

Read before you touch the MCP revisions, tasks or events.

- A request with a revision in `_meta` is stateless; one without it takes the old `initialize` path, which stays unchanged.
- Measured by hand on 2026-12-06 with a logging stdio server: Claude Code 2.1.337 and Copilot CLI 1.0.121 send `server/discover` with `2026-07-28` and no extensions.
  When the answer is not valid they fall back to `initialize` with `2025-11-25` and `tools/list` without a revision.
- `poimen mcp` keeps no task store: a wait task id encodes the call, a confirmation task id names a question the server keeps with the tool call, so the agent cannot change the arguments.
- A confirmed write runs once: the server hands an answer out once, and a later `tasks/get` never writes again.
- `tasks/cancel` of a wait answers under a new id while the old id keeps answering, so a client stops polling on the cancel.
- A group prompt asks per member, so it is never a confirmation task.
- Each `events/stream` and long tool call runs on its own thread, so the input of `serve_with` must be `Send + 'static`.
  Only waits can be cancelled: a write may have happened already, so its answer is always written.
- The end of the input cancels the waits, so a test or script that pipes one request keeps the input open until the answer (`tests/it/support/serve_answered.rs`).

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0021](../../adr/0021-mcp-2026-07-28-and-its-extensions.md): MCP `2026-07-28`: tasks, events and skills, opt-in.
