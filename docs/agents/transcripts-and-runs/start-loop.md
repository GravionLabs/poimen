# Start a loop

Read before you touch "Deliver milestone…", "Deliver…", the deliver dialog or `deliver_start.rs`.

- This is the only way the app starts a `deliver-loop`; a `deliver-loop` task mode of a user's config still works in the task picker.
  poimen registers no timer, service or autostart for a loop and never restarts one.
- Only local repositories.
- The backend validates the request again before it builds the command line.
- The trust gate runs over the project file because the `deliver-loop` shim can run a project-local copy of the skill, which is project code.
- A second start is refused while the repository has a running, not stale run, or a start by this action whose terminal exists and whose run file has not appeared yet.
- Hosting the loop's sessions in poimen (ADR 0016) is not built: the loop has no session seam yet.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0016](../../adr/0016-poimen-hosts-the-sessions-of-scripted-runs.md): sessions of scripted runs: one `poimen-client` operation, interactive, JSON-line records.
