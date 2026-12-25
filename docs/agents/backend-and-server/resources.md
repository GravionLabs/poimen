# Resources per terminal and keep awake

Read before you touch the memory, CPU, process, port or history readings of a terminal, or keep awake.

- `terminal.list` fills the memory, CPU and port fields on its copies; events and `server.json` never carry them.
- Memory is PSS on Linux, so that shared pages are not counted once per process; a process whose `smaps_rollup` cannot be read counts with its RSS.
- A CPU value is the load between two table reads: `%cpu` of procps is a lifetime average and read several hundred percent for processes that had just started.
  A child that exited between two reads is not counted, as its CPU time is gone from the table.
- Linux `ps` gives `time` only in whole seconds, so the CPU time comes from `/proc/<pid>/stat` there.
- `terminal.processes` reads a fresh `ps` table per request (two without a recent record) and is not part of `terminal.list`.
- Listening ports are not read on Windows.
- The history sampler runs only while a running terminal has a child, and its thread ends itself.
  It takes `inner` before `resources`; keep that lock order, and do not hold `inner` while `ps` runs.
- `terminal.list` takes `processes` before `inner` and does not hold `inner` while `ps` or `lsof` runs: input to every terminal waits for `inner`.
  Each run has a deadline, and a failed or timed-out read keeps the last table and ports, so `terminal.ports_changed` does not flap.
- `terminal.resize` writes `server.json` later, not under `inner` at every step of a window drag; an adopted live host reports its own size.
- Keep awake holds through a helper process on a stdin pipe, so a release or a dead server ends it.
  Windows uses `SetThreadExecutionState` through PowerShell, not `PowerCreateRequest`.
- The helper's command line and spawn live in `poimen-core::keep_awake`, shared by the server and the app.
  The app (`src-tauri/src/remote_awake.rs`, #2399) holds its own helper while a connected machine reports `server.awake_changed` `{awake: true}` and this machine's `agents.keepAwake` is on; an offline or removed machine no longer counts, and the hold ends with the app.
- Lock order: `awake` before `inner` before `subscribers`, and `runs` before `subscribers`; whoever holds `subscribers` takes neither `awake` nor `inner`, or a sweep, a publishing request and a new subscription deadlock.
  A new subscription therefore reads the held state from an atomic mirror, not from `awake`; reading it before `subscribers` is taken would lose a change.
