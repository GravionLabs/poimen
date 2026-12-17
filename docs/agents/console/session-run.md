# `poimen session run`

Read before you touch `poimen session run` or the session operation in `poimen_client::agent` that the MCP write tools share with it.

- Scripts read stdout, so it holds JSON lines and nothing else; diagnostics go to stderr.
  `idle` is not printed, and `blocked` does not end the wait.
- Exit codes are part of the contract, also named in the `poimen` help:

| Code | Outcome |
| ---- | ------- |
| 0 | `done` |
| 2 | usage |
| 3 | start failed: unknown harness or space, a harness without hooks, spawn error |
| 4 | `error` or `gone` |
| 5 | server connection lost |
| 6 | permission refused (the rule of ADR 0012) |
| 130, 143 | SIGINT, SIGTERM |

- A signal ends the wait and leaves the terminal running.
  Only `--close-on-end` types the harness's `exitInput` and closes the terminal.
- A session gets no `report_done` preamble: the script reads the result itself.
- `placement` is passed on, but the server keeps none yet.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0040](../../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) "The session operation": one `poimen-client` operation, interactive, JSON-line records.
