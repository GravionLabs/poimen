# Agent scripts and schedules on a machine

Read before you touch agent scripts or scheduled runs of a remote space.

## Decisions

- [ADR 0019](../../adr/0019-agent-scripts-format-and-runner.md): agent scripts: Markdown with frontmatter, listed tools only, trust per file.
- [ADR 0020](../../adr/0020-triggered-runs-of-agent-scripts.md): triggered runs of agent scripts, scheduled by `poimen-server` ("Remote machines").

## Scripts

- Only project scripts of the machine are listed and run, only files directly in the script directory of a space's root; a link out of it is refused.
- Trust is keyed `<machine>::<root>`, so a local trust or one of another machine never counts, and a renamed machine asks again.
- A run reads the script once, asks for trust on exactly that read and starts it with `--expect-sha256`; every refusal happens before anything is created.
- The Scripts tab of a remote space is read-only.
- The machine's `scripts.list` also lists the gh-aw workflows of `.github/workflows/` (#1888); `scripts_remote_run` takes the place and reads `.github/workflows/<file>` there, and an older server lists none.
- Not done: user scripts of the machine, and `{selection}` for a remote run (it needs `file.write`).

## Schedules

- The local server holds the schedule; the machine's server stores none and has no timer for scripts.
  The local side is in [`schedules.md`](../backend-and-server/schedules.md).
- A due time is claimed only while the machine is connected here; otherwise another app or the next announcement takes it.
- Followed runs are kept in a `0600` cache file, so a lost connection or an app restart can recover the exit code; a terminal that is gone ends the run without one.
- Until the run ends, the claim keeps the server from handing out the next due time and the runner's lock on the machine refuses an overlapping run.
- An end the local server cannot take is sent again later; a claim it no longer knows is dropped.
- Schedule consent is per file hash: a changed script asks again, and a script that cannot be read keeps its registration.
- The local reconcile leaves registrations with a `machine` alone.
