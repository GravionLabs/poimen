# Agent board

Read before you touch the agent board or the seen state of agents.

- Only a pane with `hook_agent` or a cloud run is a card; a pane of a machine that is not connected has none.
  A cloud card is no pane: its key starts with `cloud:`, so it never reaches the terminal dialog or the seen call.
- A queued cloud run has no card, and a failed one stays in Needs you while the poller lists it (there is no seen state).
- The created items of a cloud run come from its audit, after its end (at most a few per poll, none without `gh aw`); the notification of a pull request waits for them.
  A run that starts and ends between two polls is first seen finished and raises nothing.
  A `done` with a warning stays in Done.
- The board keeps no state; what became of an answer (`core/agent-answers.ts`) lives with the app, so closing and opening the board cannot send one twice.
- The answer buttons are siblings of the card button in an `hxListItem`, never inside it, and are tracked by question id: a press that began on a choice of the earlier question must not answer the next one.
- The text of a question that can be answered is never clamped: the click approves what is shown.
- An answered or stale question stays hidden by its id, because a status event arrives before the snapshot that drops the question.
- The server owns "seen": a turn counts as seen while `agent_seen_at` is newer than `agent_status_since`, so a new turn is unseen again without a reset.
  Seen is sent once per finished turn and only while the user is present.
- The filter chips are UI state per window; the search query is not kept.
- "No update for N min" comes from the server's `agent_silent_since`; there is no client setting.
- A card opens the terminal in a dialog that only observes; "Take control" is explicit and closing drops the stream, never the terminal.
  Opening marks the turn seen.
