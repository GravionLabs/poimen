# Server load: measurement

## How to repeat it

Build with `cargo build --release -p poimen-server -p poimen-pty-host`, then `pnpm load:server --terminals <N>` (Linux only; `scripts/server-load.mjs` names the other arguments).
It starts its own server and never touches the installed one.
`pnpm load:test` runs it with three terminals; the `rust-server` job of CI does too, against the debug build.

## Limits in CI

`server-load.yml` repeats the run with 50 terminals on the CI runner and compares it with `scripts/server-load-limits.json`.
Compare limits only with runs of that runner, never with the runs recorded in `docs/measurements/server-load.md`.
The limits come from the median of the first three runs there (owner decision 2026-12-27): 1.5 times for memory per terminal, 2 times for the input latency and the adoption time.
Memory per terminal is the server's RSS plus the hosts' PSS, divided by the terminals.
GitHub runs the schedule and the manual trigger only once the file is on `main`; before that, start the run of a push again (`gh run rerun`).

Each terminal prints 10,000 lines of 100 bytes to fill the scrollback and then 10 lines per second.
Every tenth timed `terminal.input` has a `terminal.rename` beside it, so that `server.json` is written during the measurement; the worst latencies include that write.
Host memory is the sum over the host processes, without the programs in the terminals; PSS counts the shared pages of the host binary once.

## What the recorded runs showed

The runs are in `docs/measurements/server-load.md`.

- The server takes about 30 MiB per terminal with a full scrollback of 120 columns.
- The rebuild from the history log is the cost of an adoption, and the rebuilds scale far less than the CPUs.
  The reason for that is not profiled, so more workers are no way to a shorter restart.
