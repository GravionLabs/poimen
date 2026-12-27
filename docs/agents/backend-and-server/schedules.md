# Schedules

Read before you touch `poimen-server/src/scheduler/`, schedules of commands or scripts, or schedule alerts.
The wire side is in `docs/protocol.md`, "Schedules".

- Times are local wall-clock times; only `Timing` of `poimen_core::schedules` maps them to instants, so daylight saving is handled in one place.
  It uses jiff because chrono is unmaintained and `cargo deny` refuses it.
- State is persisted before a start: no successful write, no start.
  A registration is persisted before the request answers.
- A due time that cannot run (script removed, changed, untrusted, invalid) is still recorded as skipped with the reason, so the triggers are stored in the registration.
- Switching a disabled script on catches nothing up.
- The limit for a clock that went back is its own, 5 minutes (owner decision 2026-12-27), not the 12 hours of the grace time: a clock that was up to 12 hours ahead would still silence every schedule that long.
- The server never reads the file of a remote script: the app sends its triggers, the server holds the due time and the app claims it.
  Remote runs are not ended as lost, because their terminals are on the machine.
- A claim of a remote run is not given up when the claiming app's connection ends, only by its age: the run goes on on the machine and the app reports its end after the next connection, so giving up at once would let a second run overlap it.
  The limit is below a day because a daily schedule's claim is made a moment after its due time.
- The app reports the end of a failed remote start again on a timer: the server holds the claim and skips the script's due times without `schedule.due`, so no event would lead to the retry.
- A run's ended tab does not survive a server restart.
- Alerts are never a toast.
- The limits inside a triggered run belong to the script runner (`--triggered`), not the server.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0040](../../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) "Scheduler": triggered runs of agent scripts, scheduled by `poimen-server`.
