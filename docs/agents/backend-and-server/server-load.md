# Server load: measurement

Read before you change what grows with the number of terminals: scrollback, `server.json` writes, host adoption.

## How to repeat it

Build with `cargo build --release -p poimen-server -p poimen-pty-host`, then `pnpm load:server --terminals <N>` (Linux only; `scripts/server-load.mjs` names the other arguments).
It starts its own server and never touches the installed one.
`pnpm load:test` runs it with three terminals; the `rust-server` job of CI does too, against the debug build.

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
