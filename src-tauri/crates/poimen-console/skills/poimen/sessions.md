# poimen sessions

`poimen session run --harness <id> --prompt <text> [--model <m>] [--cwd <dir>] [--space <id>] [--run <id>] [--task <id>] [--env KEY=VALUE].. [--name <n>] [--placement editor|panel] [--close-on-end]`

runs one agent session in a new terminal and waits for its end. stdout is JSON lines and nothing else:

- `{"type":"started","terminal":..,"space":..}` once the agent reported its start,
- `{"type":"status","status":"working|blocked|done|error|gone"}` per change,
- `{"type":"ended","status":"done|error|gone","terminal":..}` last.

`--space` defaults to the space of `POIMEN_TERMINAL_ID`. Another space needs the user's confirmation in the app.

Exit codes: 0 done, 2 usage, 3 start failed, 4 error or gone, 5 connection lost, 6 permission refused, 130 SIGINT, 143 SIGTERM. A signal ends the wait and leaves the terminal running; `--close-on-end` ends the agent and closes the terminal instead.
