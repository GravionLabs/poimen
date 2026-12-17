# Write grants

Read before you touch write grants, their persistence or the questions behind `agent.confirm`.

- An answer may only narrow a grant request; a wider answer is refused.
- One grant in `server.json` that does not parse drops all grants and keeps the spaces; grants of the backup file are never loaded.
  A downgrade to a server that does not know a field therefore drops them too, which is fail-safe: the leads ask per call.
- A restored grant is checked again like a new request (lead alive, end within bounds, spaces present).
  Pending asks are not persisted.
- Ended grants are kept for a while so that a lead learns why its grant is gone.
  The grant id in a check only ever turns a question into a refusal.
- A confirmed request and a revoke change and persist under the state lock, and fail after the server stopped writing, so the next server never undoes an answered revoke.
- A question's answer is handed out once; a restart forgets open questions.
- The running count reads reported agent status, so a burst of starts can exceed `max_agents` by the starts in flight.
- Revoking ends no terminal.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0041](../../adr/0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md): "The scoped grant" and "Lead runs".
