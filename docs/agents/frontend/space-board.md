# Space board

Read before you touch the space board or the status of a space.

## Decisions

- [ADR 0028](../../adr/0028-user-defined-status-of-a-space-and-a-space-board.md): user-defined status of a space and a board of lanes; no automatic GitHub moves.

## Notes

- The app gets the lanes resolved from the backend; with no valid lane the four default lanes apply.
  Lane editing: see [`settings/board-lanes.md`](../settings/board-lanes.md).
- A card with no status, an unknown lane id or on a read-only machine sits in the first lane.
- A drop ranks the card before the next card of the same server only, because order is stored per server.
- The lane suggestion from a pull request is a hint, never an automatic move.
- The TS `Space` type is not widened because `snapshot.ts` is at its line limit; the board reads the status through its own type.
- Every way to move a card ends in `SpaceBoardMove.move`, which shows the new lane at once and reverts on a failed write.
- A machine whose server answers `unknown_method` is read-only for the session; an offline one is blocked the same way.
