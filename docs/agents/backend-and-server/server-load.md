# Server load: measurement

Read before you change what grows with the number of terminals: scrollback, `server.json` writes, host adoption.

## How to repeat it

Build with `cargo build --release -p poimen-server -p poimen-pty-host`, then `pnpm load:server --terminals <N>` (Linux only; `scripts/server-load.mjs` names the other arguments).
It starts its own server and never touches the installed one.
`pnpm load:test` runs it with three terminals; the `rust-server` job of CI does too, against the debug build.

## Limits in CI

`server-load.yml` repeats the run with 50 terminals on the CI runner and compares it with `scripts/server-load-limits.json`.
Compare limits only with runs of that runner, never with the runs recorded below.
The limits come from the median of the first three runs there (owner decision 2026-12-27): 1.5 times for memory per terminal, 2 times for the input latency and the adoption time.
Memory per terminal is the server's RSS plus the hosts' PSS, divided by the terminals.
GitHub runs the schedule and the manual trigger only once the file is on `main`; before that, start the run of a push again (`gh run rerun`).

Each terminal prints 10,000 lines of 100 bytes to fill the scrollback and then 10 lines per second.
Every tenth timed `terminal.input` has a `terminal.rename` beside it, so that `server.json` is written during the measurement; the worst latencies include that write.
Host memory is the sum over the host processes, without the programs in the terminals; PSS counts the shared pages of the host binary once.

## Recorded run

2026-12-25, server of commit 3fcee6ef (release build of 0.87.0), AMD Ryzen 7 5800H (16 logical CPUs), 30 GiB, one run each.
The machine was busy with other work (load average 20 to 50), so the times are upper values.

| | 50 terminals | 200 terminals |
| --- | --- | --- |
| Server resident memory | 1.43 GiB | 5.61 GiB |
| All hosts, RSS | 201 MiB | 802 MiB |
| All hosts, PSS | 76 MiB | 299 MiB |
| `terminal.input`, median | 0.35 ms | 0.35 ms |
| `terminal.input`, 99th percentile | 10.0 ms | 21.9 ms |
| `terminal.input`, maximum | 17.7 ms | 62.6 ms |
| All terminals run | 3.6 s | 13.9 s |
| All hosts adopted after a restart | 3.5 s | 17.5 s |
| Lost hosts | 0 | 0 |

The server takes about 30 MiB per terminal with a full scrollback of 120 columns.

## Adoption with parallel rebuilds

2026-12-27, Linux container (`rust:1-bookworm`) in the Docker VM of an Apple M2 Pro Mac (12 CPUs, aarch64, 16 GB), release build, one run each, load average in the VM 1.2 to 1.6 before a run and up to 3.6 after it.
The recorded run above is from another machine: compare only within this table.

| All hosts adopted after a restart (`adoption.seconds`) | 50 terminals | 200 terminals |
| --- | --- | --- |
| One rebuild after the other (commit 9a677325) | 1.55 s | 6.2 s |
| Rebuilds on one thread per CPU | 0.91 s | 4.0 s |

The rebuild from the history log was the cost: of the 6.2 s with 200 terminals, reaching the hosts took 0.1 s and the rebuilds the rest (per terminal 12 ms to read the log and 18 ms in the emulator).
The rebuilds scale far less than the CPUs: one emulator took about ten times as long while 12 ran at once.
The reason for that is not profiled, so more workers are no way to a shorter restart.
