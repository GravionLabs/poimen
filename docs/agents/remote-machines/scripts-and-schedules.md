# Agent scripts and schedules on a machine

## Decisions

- [ADR 0040](../../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) "Agent scripts" and "Scheduler" ("Remote machines").

## Scripts

- Only project scripts of the machine are listed and run, only files directly in the script directory of a space's root; a link out of it is refused.
- Trust is keyed `<machine>::<root>`, so a local trust or one of another machine never counts, and a renamed machine asks again.
- A run reads the script once, asks for trust on exactly that read and starts it with `--expect-sha256`; every refusal happens before anything is created.
- The Scripts tab of a remote space is read-only.
- The machine's `scripts.list` also lists the gh-aw workflows of `.github/workflows/`; `scripts_remote_run` takes the place and reads `.github/workflows/<file>` there, and an older server lists none.

## Schedules

- The local side of a schedule is in [`schedules.md`](../backend-and-server/schedules.md).
- A due time is claimed only while the machine is connected here; otherwise another app or the next announcement takes it.
- Followed runs are kept in a `0600` cache file, so a lost connection or an app restart can recover the exit code; a terminal that is gone ends the run without one.
- An end the local server cannot take is sent again later; a claim it no longer knows is dropped.
- Schedule consent is per file hash: a changed script asks again, and a script that cannot be read keeps its registration.
