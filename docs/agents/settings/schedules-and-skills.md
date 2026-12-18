# Schedules, script schedules and MCP skills

Read before you touch the Schedules page, the schedule of a script or `mcp.skills`.

## Schedules

- Only the local server has schedules; machines have none.
- There is no schedule event, so the views poll `schedule.list`; the status bar hint and the quit confirmation poll for the life of the app.
- A failed read (older or unreachable server) empties the hint.

## Script schedules

- The switch of a script schedule is `triggers.disabledScripts` in the user config; the script file is never touched.
- A gh-aw workflow is opt-in instead (`triggers.enabledWorkflows`), so that one which also runs on GitHub never runs twice by default.
- A remote space's scripts show no schedule row, only a hint.

## MCP skills

- `mcp.skills` is on only for the boolean `true`; `poimen mcp` alone reads it, on every request.
- The app has no switch: edit `config.json`.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0021](../../adr/0021-mcp-2026-07-28-and-its-extensions.md): MCP `2026-07-28`: tasks, events and skills, opt-in.
