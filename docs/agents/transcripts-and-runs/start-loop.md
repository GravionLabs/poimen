# Start a loop

Read before you touch "Deliver milestone…", "Deliver…", the deliver dialog or `deliver_start.rs`.

- "Agent with prompt" of the dialog is not a loop: it goes through the agent actions (start gate, trust, worktree, run badge), never `deliver_start`, so it writes no run file and the second-start refusal does not apply to it.
  Its placeholders are a subset, because the target has no title or URL, and a milestone has no issue numbers (owner decision: no fetch for them).
- `deliver.enabled: false` hides both ways; unset offers the dialog even without `deliver-loop`, which then offers the prompt alone.
- This is the only way the app starts a `deliver-loop`; a `deliver-loop` task mode of a user's config still works in the task picker.
  poimen registers no timer, service or autostart for a loop and never restarts one.
- Only local repositories.
- Turning Deliver off hides only what starts a loop: the Runs view, lead runs and `run.events` are not GravionLabs-specific and stay.
- The backend validates the request again before it builds the command line.
- The trust gate runs over the project file because the `deliver-loop` shim can run a project-local copy of the skill, which is project code.
- A second start is refused while the repository has a running, not stale run, or a start by this action whose terminal exists and whose run file has not appeared yet.
- Hosting the loop's sessions in poimen (ADR 0040) is not built: the loop has no session seam yet.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0040](../../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) "The session operation": sessions of scripted runs, one `poimen-client` operation, interactive, JSON-line records.
