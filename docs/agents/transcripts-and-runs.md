# Transcripts, token totals and agent runs

Transcripts, the Flow tab, token totals, `run.events` and the Runs view.
Notes follow the rules in `docs/agents-md-refs/notes.md`.
Read the topic file before you touch its topic.

- `transcripts-and-runs/transcripts.md`: before you touch transcript reading, the Output tab, main agent messages or the text of the agent board cards.
- `transcripts-and-runs/token-totals.md`: before you touch the token totals of panes, spaces, runs or Flow nodes.
- `transcripts-and-runs/flow.md`: before you touch the Flow tab or a Flow editor tab, its graph, its watches or its workers.
- `transcripts-and-runs/run-events.md`: before you touch `run.events`, the event directory, the attribution of runs or keep-awake for runs.
- `transcripts-and-runs/run-state.md`: before you touch the run reducer, the app's run file reader, its retention limits or its fixtures.
- `transcripts-and-runs/run-commands.md`: before you touch the stop or answer controls of a run or the writing of command files.
- `transcripts-and-runs/runs-view.md`: before you touch the Runs view, the Events tab, the milestone overview, lead runs, "Show terminal" or the pane status from runs.
- `transcripts-and-runs/start-loop.md`: before you touch "Deliver milestone…", "Deliver…", the deliver dialog or `deliver_start.rs`.

## Decisions

Read the ADRs that bind your change before you make it; the topic files name those of one topic.

- [ADR 0040](../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md): scripted runs, agent scripts, triggered runs and gh-aw, and which source Flow and Events show.
- [ADR 0041](../adr/0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md): scoped write grant, lead runs and `wait_any`.
