# Runs view, lead runs and pane status

Read before you touch the Runs view, the cloud runs, the Events tab, the milestone overview, lead runs, "Show terminal", run notifications or the pane status from runs.

## Views

- The Events tab lists the runs of the same `Deliver` cards as the Runs view, with no second watcher, and only those of the active pane's machine.
- A remote card stays with its last state while its machine is configured but not connected.
- Colors come from `tone` only, through the `--h-*` tokens, never from `outcome`.
- The first read of a repository only sets the baseline of the run notifications.
- The milestone overview works without GitHub: it falls back to the subjects of the runs.

## Pane status

- A run is linked to a pane only through `host["poimen.terminal"]`, not the `paneOf` fallback.
- A running run keeps its pane `working` after Stop.
  An attention of the run blocks the pane only when no task is left open: a gate for the human does not block the session while the run still works.
- The rule is applied to the snapshot, so every status display agrees.
  `map_hook` stays unchanged (harness independent), and remote terminals and the TUI do not get the rule.

## Lead runs and task terminals

- Lead runs are joined from the run records, the member runs, the snapshot and the active grants; nothing is stored.
  The `orchestrate@1` records are no Events rows.
- The styles of the lead runs are in `src/styles.css`: a nested component with `styleUrl` breaks the specs that override `DeliverView`.
- "Show terminal" of a task matches only `Terminal.run` and `Terminal.task`, which the server sets, never output, tab names or event fields.
  The newest is picked by the counter in the terminal id, since the snapshot has no creation time.

## Cloud runs

- The `gh aw audit --json` shape and its downloaded files were taken from the gh-aw source, not from a recorded run; check them against a real run when you have the extension.
- The audit has no staged flag: it is read from the downloaded `aw_info.json`, the preview from `agent_output.json`.
- One audit downloads the artifacts of its run, so a poll makes only a few new ones; a long history fills in over several polls.
- A cloud run is not a `Deliver` card: keep it out of the run state, the run notifications and the pane status.
- The first bundle is at its budget: the cloud-run reader is imported at startup only dynamically, and the list keeps its styles inline.
  A later reader (board, notifications) that loads with the app must not import it statically.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0016](../../adr/0016-poimen-hosts-the-sessions-of-scripted-runs.md): sessions of scripted runs: one `poimen-client` operation, interactive, JSON-line records.
- [ADR 0018](../../adr/0018-scoped-write-grant-and-lead-runs-for-orchestration.md): scoped write grant, lead runs and `wait_any`.
- [ADR 0038](../../adr/0038-github-agentic-workflows-in-poimen.md) "Cloud runs": read with `gh`, polled while the app runs, finished runs cached.
