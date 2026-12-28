# Run files on the server and `run.events`

Read before you touch `run.events`, the event directory, the attribution of runs or keep-awake for runs.

- `agent_events::shared_dir` (`AGENT_EVENTS_DIR` or the per-user default) is where poimen expects run files, and the server gives it to every terminal as `AGENT_EVENTS_DIR`.
  A request's own value wins.
- The legacy `<common-dir>/.agents/events` of a repository is read too, for one minor version of agent-events (remove from 0.4).
- Three readers use the same rules of `poimen_core::agent_events` (`attribute` by `origin`, merge by `(run, seq)`): `poimen-server` for `run.events` and keep-awake, the app (`deliver/tail.rs`) for local files, and `poimen mcp` ([reads](../console/mcp-reads.md)).
  Change the rule there, not in one reader.
- A writer that honors `AGENT_EVENTS_DIR` but writes no `origin` is attributed only through `Terminal.run`, so its run can be missing from the Runs view and the Events tab.
- A shared run keeps its repository root once followed, and is sent under one root only.
- The server writes one kind of run file of its own, the denials of a sandbox (`sandbox/denials.rs`); it never writes a file of another writer.
- The lock order is `runs`, then `subscribers`.
  `add_subscriber` sends the replay under the `runs` lock before it lists the subscriber, so a reconnect gets every event once.
- The server's age filter is looser than the app's: `deliver::recent` applies the exact rule to remote runs.
- Tests set their own event directory (`Dependencies::events_dir`, `Sources`), never the user's.
- poimen has no delivery logic: it starts a loop ([start a loop](start-loop.md)) and shows what the run files say.
  The user's view is `site/guide/objective-runs.md`.
- The wire is described in `docs/protocol.md` "Runs".
