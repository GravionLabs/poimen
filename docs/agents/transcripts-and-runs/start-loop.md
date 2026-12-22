# Start a loop

Read before you touch "Deliver milestone…", "Deliver…", the deliver dialog or `deliver_start.rs`.

- "Agent with prompt" of the dialog is not a loop: it goes through the agent actions (start gate, trust, worktree, run badge), never `deliver_start`, so it writes no run file and the second-start refusal does not apply to it.
  Its placeholders are a subset, because the target has no title or URL, and a milestone has no issue numbers (owner decision: no fetch for them).
- `deliver.enabled: false` hides both ways; unset offers the dialog even without a runner, which then offers the prompt alone.
- No runner is built in, not even `deliver-loop` (owner decision 2026-12-22): poimen knows no skill.
  The webview sends only the name of a runner, so no command comes from it.
  poimen registers no timer, service or autostart for a runner and never restarts one.
- A milestone title is text of whoever may edit milestones, and it is typed into a shell.
  Quoting must hold for fish (a backslash in single quotes escapes) and PowerShell (typographic quotes end a string), and a batch file parses its arguments a second time.
- Only local repositories.
- Turning Deliver off hides only what starts a loop: the Runs view, lead runs and `run.events` are not GravionLabs-specific and stay.
- The backend validates the request again before it builds the command line.
- The trust gate runs over the project file because a runner can run code of the project, as the `deliver-loop` shim does with a project-local copy of the skill.
- A second start is refused while the repository has a running, not stale run, or a start by this action whose terminal exists and whose run file has not appeared yet.
  A runner that writes no events therefore blocks the next start until its terminal is gone.
- Hosting the loop's sessions in poimen (ADR 0040) is not built: the loop has no session seam yet.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0040](../../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) "The session operation": sessions of scripted runs, one `poimen-client` operation, interactive, JSON-line records.
