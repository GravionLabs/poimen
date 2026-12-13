# Agent board

Read before you touch the agent board or the seen state of agents.

- Only a pane with `hook_agent` is a card; a pane of a machine that is not connected has none.
  A `done` with a warning stays in Done.
- The board keeps no state.
- The server owns "seen": a turn counts as seen while `agent_seen_at` is newer than `agent_status_since`, so a new turn is unseen again without a reset.
  Seen is sent once per finished turn and only while the user is present.
- The filter chips are UI state per window; the search query is not kept.
- "No update for N min" comes from the server's `agent_silent_since`; there is no client setting.
- A card opens the terminal in a dialog that only observes; "Take control" is explicit and closing drops the stream, never the terminal.
  Opening marks the turn seen.
