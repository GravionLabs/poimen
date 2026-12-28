# Bots and GitHub triggers

Read before you touch "New bot…", GitHub triggers of a script or their polling.

## Bots

- A bot is a script whose repository root has `SOUL.md`.
- Creating a bot refuses the home directory and the user configuration as its place, as the runner does, and a failure removes only what the call created.
- Creating forgets a trust left over for the script's path: nothing is trusted or registered without the user's answer.
- Only the user config sets `triggers.*`.
- A script of a machine is never registered for a GitHub trigger.

## Polling

- `gh` is asked on its own thread, one poll at a time, only for bots whose registered hash has the schedule consent.
  A changed file is still polled and its events are skipped.
- The position is the newest issue event id, and for `ci_failed` the handled run ids, because a run can fail after one with a higher id.
  A new hash starts over with a first poll that starts nothing.
- After the `gh` calls, registration, hash, consent and position are checked again under the lock.
  The inbox is written and the state persisted before the script starts.
- The wait and the error of a trigger are in memory only.
- A test server gets its `gh` as `Dependencies::github_runner`.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0040](../../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) "Triggers" and "Bots": bots and polled `gh` events.
