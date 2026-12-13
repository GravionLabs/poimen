# Run state: reducer and app reader

Read before you touch `agent_events::Reducer`, the app's run file reader, its retention limits or its fixtures.

- poimen depends on the agent-events core only (GravionLabs/agent-events ADR 0001): a profile is never required, and profiles and unknown types and fields are ignored.
- Two profile types are kept anyway, `deliver.worker` and `deliver.session`.
  They add rows with worker data and change neither the run state, the event count nor the tone.
  The wire carries the raw events, so a new field of the reducer's output needs no new `PROTOCOL_VERSION`.
  The Events tab does not list `deliver.session` rows.
- The fixtures in `src-tauri/crates/poimen-core/fixtures/agent-events/` are copied from agent-events.
  The pinned tag is recorded only in the `tag:` line of `SOURCE.txt`: to update, copy `fixtures/state/*` and `fixtures/directory/` of the new tag and change that line.
- `run.finished` lists open tasks as cancelled, so `Run.leftOpen` keeps them to show them as left open.
- A file of an old run is read in full only when its subject is shown, and the subject comes from its first line.
- Older runs of a shown subject stay past the recent limits, and the frontend, not the backend, drops closed milestones: the backend does not know whether one is open.
- The app watches one root per repository, since worktrees share the events.
- The legacy `<repo>/.agents/deliver-loop/status.json` is read only when there are no runs; this fallback is to be removed.
