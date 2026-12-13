# Resources per terminal and keep awake

Read before you touch the memory, CPU, process, port or history readings of a terminal, or keep awake.

- `terminal.list` fills the memory, CPU and port fields on its copies; events and `server.json` never carry them.
- Memory is PSS on Linux, so that shared pages are not counted once per process; a process whose `smaps_rollup` cannot be read counts with its RSS.
- The CPU value of procps is a lifetime average, not the load between two reads.
- `terminal.processes` reads a fresh `ps` table per request and is not part of `terminal.list`.
- Listening ports are not read on Windows.
- The history sampler runs only while a running terminal has a child, and its thread ends itself.
  It takes `inner` before `resources`; keep that lock order, and do not hold `inner` while `ps` runs.
- Keep awake holds through a helper process on a stdin pipe, so a release or a dead server ends it.
  Windows uses `SetThreadExecutionState` through PowerShell, not `PowerCreateRequest`.
