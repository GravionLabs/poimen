# Space board

The space board shows where your work stands: every space is a card in a lane such as *Todo*, *In progress*, *In review* or *Done*. You decide which lane a space is in; poimen never moves a card by itself. The agent status (working, blocked, done) is a different thing and stays on the card as it is.

<Screenshot src="board-dark.png" light="board-light.png" alt="The space board with the lanes Todo, In progress, In review and Done, each with cards of spaces showing repository, branch, machine and the agents with their status" caption="The space board: one card per space in the lane of its status (demo data, follows the site theme)." />

## Open the board

Run **Open Space Board** in the command palette. The board opens as a tab in the editor area and shows the spaces of this computer and of your [remote machines](/guide/remote-machines) in the same lanes.

A card shows the name of the space, its repository and branch, the machine (*This Mac* for a local space), the pull request of the branch with its state, and the agents of the space with their status. The field above the lanes filters the cards by space, repository, branch, machine or agent; it hides cards, never lanes.

## Lanes

Without your own lanes the board has four:

| Lane | Id | Note |
|---|---|---|
| Todo | `todo` | The first lane: a space without a status is shown here. |
| In progress | `in-progress` | The start lane: a task started from an issue begins here. |
| In review | `in-review` | |
| Done | `done` | A label, not an action. |

The status of a space is stored by `poimen-server` with the space, so it survives a restart and a second client sees the same board. A space whose lane no longer exists is shown in the first lane and keeps its status until the lane returns.

## Set the status of a space

Each of these writes the new lane and the place in it, and nothing else:

- **Drag** a card into another lane, or to another place in its lane.
- **Card menu:** press the arrow button on a card, right-click it, or press Shift+F10 or the Menu key, then pick a lane under **Move to…**.
- **Keyboard:** on a focused card, Alt+Left and Alt+Right move it to the previous or next lane, Alt+Up and Alt+Down one place up or down.
- **Command palette:** **Move Space to** *lane* moves the space of the focused pane.

A space started from an issue with *Start task from issue…*, or in a worktree an agent created through [`start_agent`](/guide/mcp), begins in the start lane. Any other new space has no status and shows in the first lane.

### Suggested moves

A lane can carry a hint for a pull request state: open, draft or merged. When the pull request of a card has that state and the card is in another lane, the card offers a button such as **Move to In review?**. Nothing moves until you click it. The default lanes have no hint.

## Edit the lanes

The lanes are part of your settings (`spaces.board.lanes` in `config.json`), so they go through export and import like any other key.

1. Open **Settings > Workspace > Board lanes**.
2. Edit a lane in its row:
   - Type a new name. The id of the lane stays, so a status written on a remote machine keeps its meaning.
   - Pick a color, or press **No color**.
   - Tick **Start** to make this the lane a started task goes to.
   - Pick a hint: **No hint**, **Pull request open**, **Pull request draft** or **Pull request merged**.
   - **Up** and **Down** change the order. The first lane is the one for spaces without a status.
3. To add a lane, type its name under **New lane** and press **Add lane**.
4. To remove a lane, press **Remove**. The dialog asks which lane takes its spaces and says how many move, for example *Move 2 spaces to Todo.* Press **Remove lane**. At least one lane has to remain.

Renaming, recoloring and reordering change only the lane list and write nothing to any space.

## What the board does not do

- **No automatic moves.** An open, draft or merged pull request never moves a card; a lane hint only offers the move.
- **Nothing is closed.** Moving a card to *Done* does not close, stop or delete the space, its terminals or its worktree. Cleaning up finished work is separate, see [Agents](/guide/agents).
- **The sidebar keeps its order.** Dragging spaces in the sidebar does not change their status, and the board does not reorder the sidebar.

## When something goes wrong

| What you see | What to do |
|---|---|
| A card is dimmed and cannot be dragged | Its machine is offline. Connect it again; the card keeps its lane. |
| *The poimen-server on … is too old for the board* | The machine runs an older `poimen-server`: update it. Until then its cards sit in the first lane and cannot be moved. |
| *Could not move …* | The server did not accept the write. The card goes back to its lane; try again once the server is reachable. |
| A space shows in the first lane although you moved it | Its lane was removed, or it was moved on another computer with other lanes. Move it again, or add the lane back with the same id. |
| A removed lane's spaces kept the old lane | They are on a machine that was not reachable. They show in the first lane until you move them. |
