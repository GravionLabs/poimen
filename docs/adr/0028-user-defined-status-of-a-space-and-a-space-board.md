# ADR 0028: User-defined status of a space and a space board

- Status: Proposed
- Date: 2026-12-03
- Issues: #1373
- Builds on: [ADR 0010](0010-terminal-panel-for-shells-in-the-app.md), [ADR 0008](0008-remote-machines-over-ssh.md)

## Context

The sidebar lists spaces in one order. It says what an agent does (`working`, `blocked`, `done`, from hooks), not where the work stands: not started, in progress, waiting for review, finished. With several agents and worktrees (ADR 0025, 0027) the user keeps that in their head or in GitHub.

The wish is a board: lanes of a status, a card per space, a drop moves a card. Orca's workspace board (`sidebar/workspace-board/`, `src/shared/workspace/status/`, commit dff9da6) is the reference. Its pitfalls are the ones to avoid here:

- two drag paths (board and list) that wrote the status differently;
- a drop into a lane that a filter hides, so the card vanished;
- ids that were not qualified by the host, so two machines' spaces collided.

Facts in poimen that constrain the design:

- "The backend owns state" (`AGENTS.md`). The placement of a tab is a server field for the same reason (ADR 0010): the TUI and a second app see it, and it survives a restart.
- `Space` already has an additive, optional `issue` (`{number, url}`, #1478), written by `space.create` and persisted in `server.json`.
- A remote machine runs its own `poimen-server` and owns its spaces (ADR 0008). Its server may be older than the app.
- Agent status (`working`, `done`) is derived from hooks and is a different thing. It stays untouched.
- `gh` runs in the client, never in the server (no stored secret, ADR 0008).
- Non-destructive: a UI gesture never closes, archives or deletes anything.

## Decision

A space has a **status**: the id of a lane. A **board** view shows the spaces in lanes by status. The status is the user's, not derived.

### Where the status lives

- `Space` gets two optional fields, persisted in `server.json` with the space: `status` (a lane id) and `status_order` (an integer, the rank within the lane on this server). Both absent for a space that was never placed, and a missing field reads as the default lane. Nothing is rewritten for existing spaces.
- A lane id is a slug: `[a-z0-9-]`, 1 to 32 characters. The server checks the form and nothing else: it does not know the lane list, so a drop of a space of a remote machine into a lane that machine has never heard of still works.
- The status is independent of the agent status, of `Tab.placement` and of the space order of the sidebar. The sidebar keeps its order; the board has its own.

### Lanes

- Lane definitions are user configuration, not space state: `spaces.board.lanes[]` in the user config, `{ id, name, color }`, in the order shown. They are edited in Settings (like `layouts[]`, ADR 0011) and go through import and export like any key.
- Default lanes when the key is absent: `todo` "Todo", `in-progress` "In progress", `in-review` "In review", `done` "Done". The ids of the defaults never change when the user renames a lane, so a status written on a remote machine keeps meaning the same lane.
- Edit: rename and recolor change the entry only. Reorder changes the array only. Add creates an entry with a new slug id. **Remove** asks which lane takes the spaces (the first lane by default, "Move N spaces to <lane>"), writes that lane's id to each of them (`space.set_status` per space, on each connected server), and then deletes the entry. A space on an unreachable machine keeps its old id; an id that matches no lane is shown in the first lane and is not rewritten, so nothing is lost and the card is found again when the lane returns. At least one lane must remain.
- The first lane is the default lane: spaces without a status are shown there.

### What a drop writes

- One request, `space.set_status {space_id, status, before?}`, is the only write of the board, and the only path: board drag, a card menu "Move to", the keyboard and the command palette all call it through one service. Dragging inside the sidebar list does not change the status.
- `status` sets the lane. `before` (a space id of the same server, or absent for the end of the lane) sets the rank: the server gives the space a rank between its neighbors and, when no gap is left, renumbers the lane. It answers `{space}` and publishes `space.changed` (the existing event, now also on a status or rank change).
- A drop writes the status and the rank, nothing else. It never closes, archives, stops or deletes a space or a terminal, never changes a tab, and never touches the worktree or the issue. A lane called "Done" is a label, not an action. Cleaning up finished work stays what ADR 0027 and "Clean up merged tasks" do, on their own rules.
- A filter never hides a lane while a card is dragged: every lane is a drop target, and a card the filter would hide after the drop stays shown until the drag ends, then the filter applies. A write that fails (server gone) puts the card back and shows the error, as every request does.

### Remote spaces

- The machine's server owns the field of its spaces (ADR 0008). The app writes it with the same request over the machine's connection; the board addresses a card by `(machine, space_id)`, never by the bare space id, so the spaces of two machines with the same id do not collide. The same qualified key is used for selection, drag and focus.
- The lane list is the app's: all machines' spaces are shown in the same lanes. Order within a lane: a rank is only comparable on one server, so the board lists the local spaces first and then each machine's spaces in the order of the sidebar's machines, each group by its rank. A drop writes the rank relative to the neighbors of the same server only.
- A machine whose server does not know `space.set_status` (`unknown_method`) is read-only on the board: its cards sit in the default lane, drag is off with a tooltip that names the missing server version. Nothing else on that machine changes. An offline machine's cards are dimmed and cannot be dragged.

### GitHub

- **A lane does not follow GitHub, and nothing moves a space by itself.** An open, draft or merged pull request does not write a status. The reasons: the server has no `gh` (the client has), a lane the user defined would get a meaning the user did not give it, an automatic write is a change the user did not make, and the same pull request state would mean different things in different workflows (a team that reviews before the pull request, one that merges at once).
- The card shows what the app already knows. For a space with a linked issue (`Space.issue`) or a branch, the pull request state (open, draft, merged) comes from the existing GitHub views and `gh` client, on the client that shows the board, with the same cache. The badge is read-only information.
- A lane may carry an optional hint `suggest: "pr_open" | "pr_draft" | "pr_merged"` in its config. When a card's pull request state matches a lane's hint and the card is in another lane, the card shows "Move to <lane>?"; one click sends `space.set_status`. Nothing happens without the click, and the hint is off in the default lanes.
- **The task picker.** The picker (`TaskStarter`) creates a space for an issue, with `Space.issue`. `space.create` gets an optional `status`; the picker and a worktree start of an agent (ADR 0025, 0026) pass the id of the lane flagged `start` in the config, which is `in-progress` in the default lanes, so work that was just started is not shown as "Todo". A space made any other way has no status. Finishing a task (pull request merged, worktree removed by ADR 0027) does not move the space. The picker does not read statuses and does not hide issues that already have a space.

### Protocol

- `Space` gains `status` and `status_order`, `SpaceCreate` gains `status`, and `space.set_status` is new. All of them are additive: a missing field has a meaning (the default lane), an older server ignores `status` of `space.create` and answers `unknown_method` to `space.set_status`, and the app handles both (see Remote spaces; for the local server, which is always as new as the app, there is no gap). **`PROTOCOL_VERSION` stays 13**, because the app must not refuse an older server that only lacks the board, which a version step would do (the app refuses a server of another protocol). Only an incompatible change would step it.
- `poimen-protocol` gets the fields, `SetSpaceStatus` and a parsing test for each: a space without the fields, with them, an invalid lane id, `before` of another server's space, an unknown field of a newer server ignored. `docs/protocol.md` documents the request, the fields and the event change.

### App, TUI and console

- The board is a view of the app (new tab in the editor area or the space panel, decided in the implementation PBI by the style guide). The TUI and `poimen` console can list the status and set it (`poimen space status <space> <lane>`) later; they read the same field. Lane definitions are read from the user config of the machine the client runs on.

## Consequences

- One server-owned field gives the same board to the app, the TUI and a second client, and it survives a restart, like the placement of ADR 0010.
- The server stays ignorant of lanes. Renaming and recoloring a lane writes nothing to any space; removing one writes only to the affected spaces.
- Remote machines work with a plain protocol, and an old machine degrades to a read-only default lane instead of an error.
- Two clients on different machines can have different lane lists; a status id that is unknown to one of them shows in its first lane. This is accepted: lanes are user configuration, and the default ids are stable.
- Ranks of different servers cannot be interleaved in a lane. Mixed local and remote cards are grouped, not merged.
- A user who wants "In review" to follow the pull request must click. This keeps the board honest and costs a click.
- The status is a second per-space state next to the agent status; the card and the sidebar must keep them apart visibly.

## Alternatives

- **Status in the app's `UiState`.** No protocol change, but it breaks "the backend owns state": the TUI and a second client would not see it, and it would be lost with the app's state (the reason ADR 0010 rejected the same for the panel).
- **Lane definitions in the server.** One list for all clients, but then each machine's server needs its own list (a drop on a remote space would need a lane the remote knows) and the removal of a lane would have to reach every server. The user-config list with stable ids is simpler and matches layouts (ADR 0011).
- **A status derived from GitHub** (open, draft, merged pull request). Needs no user gesture, but the server has no `gh`, spaces without an issue or pull request would have no place, and lanes would no longer be the user's. Kept only as the optional, click-to-apply hint.
- **Automatic moves on a pull request event.** A write the user did not make, and wrong whenever the workflow differs. Rejected.
- **Bump `PROTOCOL_VERSION`.** Clear break for old servers, but it makes the app refuse a remote server for a feature it does not need. Rejected while every change is additive.
- **Reuse the space order of the sidebar as the lane order.** One list, but a drop between lanes would reorder the sidebar, and the sidebar order has its own rules. Rejected: the board has its own rank.
- **A drop that also acts (Done closes the space, archives it).** Fast for a user who wants it, but breaks "non-destructive" and ADR 0027's rules on when a worktree is removed. Rejected.
