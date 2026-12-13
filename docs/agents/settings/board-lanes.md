# Board lanes

Read before you touch `spaces.board.lanes` or the "Board lanes" page.

- Every edit writes the whole list, and the writer refuses what the loader would warn about, an empty list included.
- A new lane gets a slug id from its name; ids never change on rename.
- Removing a lane moves its spaces first; a failed move keeps the lane.
  Spaces on a blocked machine keep their id and show in the first lane.
- The last lane cannot be removed.
- The board itself: [`frontend/space-board.md`](../frontend/space-board.md).

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0028](../../adr/0028-user-defined-status-of-a-space-and-a-space-board.md): user-defined status of a space and a board of lanes; no automatic GitHub moves.
