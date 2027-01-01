# Server load: recorded runs

Repeat a run with `pnpm load:server --terminals <N>` on release builds of `poimen-server` and `poimen-pty-host` (Linux only; `scripts/server-load.mjs` names the arguments).
The limits of CI are in `scripts/server-load-limits.json`; they hold for runs of the CI runner only, not for the recorded runs of other machines below.

## Recorded run

2026-12-25, server of commit 3fcee6ef (release build of 0.87.0), AMD Ryzen 7 5800H (16 logical CPUs), 30 GiB, one run each.
The machine was busy with other work (load average 20 to 50), so the times are upper values.

|                                   | 50 terminals | 200 terminals |
| --------------------------------- | ------------ | ------------- |
| Server resident memory            | 1.43 GiB     | 5.61 GiB      |
| All hosts, RSS                    | 201 MiB      | 802 MiB       |
| All hosts, PSS                    | 76 MiB       | 299 MiB       |
| `terminal.input`, median          | 0.35 ms      | 0.35 ms       |
| `terminal.input`, 99th percentile | 10.0 ms      | 21.9 ms       |
| `terminal.input`, maximum         | 17.7 ms      | 62.6 ms       |
| All terminals run                 | 3.6 s        | 13.9 s        |
| All hosts adopted after a restart | 3.5 s        | 17.5 s        |
| Lost hosts                        | 0            | 0             |

The server takes about 30 MiB per terminal with a full scrollback of 120 columns.

## Adoption with parallel rebuilds

2026-12-27, Linux container (`rust:1-bookworm`) in the Docker VM of an Apple M2 Pro Mac (12 CPUs, aarch64, 16 GB), release build, one run each, load average in the VM 1.2 to 1.6 before a run and up to 3.6 after it.
The recorded run above is from another machine: compare only within this table.

| All hosts adopted after a restart (`adoption.seconds`) | 50 terminals | 200 terminals |
| ------------------------------------------------------ | ------------ | ------------- |
| One rebuild after the other (commit 9a677325)          | 1.55 s       | 6.2 s         |
| Rebuilds on one thread per CPU                         | 0.91 s       | 4.0 s         |

The rebuild from the history log was the cost: of the 6.2 s with 200 terminals, reaching the hosts took 0.1 s and the rebuilds the rest (per terminal 12 ms to read the log and 18 ms in the emulator).
The rebuilds scale far less than the CPUs: one emulator took about ten times as long while 12 ran at once.
The reason for that is not profiled, so more workers are no way to a shorter restart.

## CI runner: the limits

The limits of `scripts/server-load-limits.json` come from the first three runs of the load job (`.github/workflows/server-load.yml`) on the CI runner, 50 terminals, release build; the complete outputs are in `runs` of that file.

| Run                                                                           | Date       | Event    | Measured commit | CPU                | Memory per terminal          | `input.p99Ms` | `adoption.seconds` |
| ----------------------------------------------------------------------------- | ---------- | -------- | --------------- | ------------------ | ---------------------------- | ------------- | ------------------ |
| [52101909871](https://github.com/GravionLabs/poimen/actions/runs/52101909871) | 2026-12-27 | push     | 520a3f42        | AMD EPYC 9V74      | 31809269.76 bytes (30.3 MiB) | 1.545         | 0.947              |
| [52219103754](https://github.com/GravionLabs/poimen/actions/runs/52219103754) | 2026-12-28 | schedule | a36642f0        | Intel Xeon 6975P-C | 32241254.4 bytes (30.7 MiB)  | 1.237         | 0.675              |
| [53031722762](https://github.com/GravionLabs/poimen/actions/runs/53031722762) | 2026-12-31 | push     | 2e40fd6b        | AMD EPYC 9V74      | 31729971.2 bytes (30.3 MiB)  | 1.778         | 0.948              |
| Median                                                                        |            |          |                 |                    | 31809269.76 bytes (30.3 MiB) | 1.545         | 0.947              |

The limits are the median times the factors of the decision: 1.5 for the memory per terminal (47713905 bytes), 2 for `input.p99Ms` (3.09 ms) and 2 for `adoption.seconds` (1.894 s).
A scheduled run measures `release/next`, so its commit differs from the commit GitHub shows for it.

### When the limits are taken again

Take them again when a change makes the server heavier or slower on purpose, or when the runner of the job changes.
Run the job three times (`gh workflow run server-load.yml --ref <branch>` or the weekly schedule), take the median of each number, apply the factors above, and replace `limits` and `runs` of `scripts/server-load-limits.json` together, each run with its `url`.
