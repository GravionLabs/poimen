# `poimen session run`

- Scripts read stdout, so it holds JSON lines and nothing else; diagnostics go to stderr.
  `idle` is not printed, and `blocked` does not end the wait.
- Exit codes are part of the contract, named in the `poimen` help.
- A signal ends the wait and leaves the terminal running.
  Only `--close-on-end` types the harness's `exitInput` and closes the terminal.
- A session gets no `report_done` preamble: the script reads the result itself.
- `placement` is passed on, but the server keeps none yet.

## Decisions

- [ADR 0040](../../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) "The session operation": one `poimen-client` operation, interactive, JSON-line records.
