# ADR 0023: Space panel on the right beside the pane editor

- Status: Accepted (owner decision 2026-12-17)
- Date: 2026-11-30
- Issues: #1423, Feature #1422, Feature #1400, #1402, #1406
- Builds on: [ADR 0010](0010-terminal-panel-for-shells-in-the-app.md)

## Context

The app has no panel on the right. `src/app/app.html` is one `hx-app-shell` whose `panel` slot is unused. The left Explorer lists directories only; files are reached through Changes, terminal file links or the external editor.

Two features want a file tree:

- Feature [#1400](https://github.com/GravionLabs/poimen/issues/1400), the pane editor: an editor tab per pane with a tree of that pane's root, the git root of its `foreground_cwd`, else of its `cwd` ([#1402](https://github.com/GravionLabs/poimen/issues/1402)). It has file tabs, where a single click opens a preview tab and a double click or an edit pins it ([#1406](https://github.com/GravionLabs/poimen/issues/1406)).
- Feature [#1422](https://github.com/GravionLabs/poimen/issues/1422), after owner feedback on Orca's right sidebar (2026-11-27): a panel that follows the active space, with its files, changed files and pull request checks, usable without opening an editor first.

The two roots differ when a pane works outside its space's directory, for example after `cd` into another worktree. This ADR decides what the panel shows, how it follows the active space and how its tree relates to the pane editor's tree. The options:

- **(a) Panel tree only.** The pane editor has no tree and opens files from the panel.
- **(b) Both trees, one shared component.**
- **(c) No panel.**

## Decision

Option (b): the app gets the space panel, the pane editor keeps its own tree, and both trees are one component.

### The panel and its sections

The panel sits in the `panel` slot of `hx-app-shell`, right of the editor area. It can be shown, hidden and resized; open state and width are UI state. It holds three collapsible sections, always in this order:

1. **Files**: the tree of the active space's own directory, with git status.
2. **Changes**: the changed files of that directory. A click opens the file's diff in the Changes tab of the directory ([#1427](https://github.com/GravionLabs/poimen/issues/1427)); the click rule for files below does not apply to these rows. Hidden when the directory is not in a git repository.
3. **Checks**: the pull request of the directory's branch and its check runs. Hidden when there is no pull request.

Ports are not a section; [#1376](https://github.com/GravionLabs/poimen/issues/1376) decides their place first.

### The active space

The active tab of the focused editor group sets the active space:

| Active tab | Active space |
| --- | --- |
| Terminal (also a split tab), flow, pane editor | The space of its pane |
| Space overview | That space |
| Changes of a directory | The space that contains the directory (`spaceContaining`) |
| File preview, Settings, GitHub, Runs, Scripts, no tab | Unchanged |

A file preview never changes the active space, so a click in the panel does not move the panel. A Changes tab whose directory no space contains leaves it unchanged too.

The panel's root is the space's own directory (`Space.cwd`). It does not follow `cd` in a terminal; that is the pane editor's root. For a space without a directory, and for a space of a remote machine (out of scope of #1422), the panel says so and reads nothing.

### No active space

No space is active when no tab has set one since the app started, or when the active space was closed and no tab has set another. The panel keeps its open state and width and shows one empty state, "No space is active", without sections. It watches no directory and asks neither git nor GitHub. A hidden panel does neither as well.

### Clicks and the editor they open

Both trees use the rule of #1406: a single click opens a preview tab, which the next single click replaces; a double click pins the tab, and so does an edit once files can be edited. A click on a file that is already open activates its tab. Where the tab opens depends on the tree:

| Click in | Opens |
| --- | --- |
| Panel tree | The file preview tab `preview:<path>` in the focused editor group |
| Pane editor tree | A file tab inside that pane editor (until #1406: the one read-only view of #1402) |

A click in the panel never opens or changes a pane editor, even when one for the same space is open. The context menu entry "Open in pane editor" ([#1426](https://github.com/GravionLabs/poimen/issues/1426)) is the explicit way from the panel into a pane editor. The existing "Preview" menu entries and palette entry keep opening pinned tabs.

### One tree component

The tree is one component over the file backend of [#1401](https://github.com/GravionLabs/poimen/issues/1401) (`fs_list`, `fs_watch`). Its input is a root; it reports a single and a double click and leaves opening to its host. The panel passes the space's directory, the pane editor passes its pane's root. Git status colors, filter and context menu belong to the component, so a host gets them without a second implementation. Whichever of #1402 and [#1425](https://github.com/GravionLabs/poimen/issues/1425) is built first creates the component; the other reuses it.

## Consequences

- Files, changes and checks of a space are visible without opening an editor, and each pane editor still shows the worktree its agent works in.
- #1402 keeps its scope. Its tree has to be built as a component that does not depend on the pane editor.
- With both open, two trees can be on screen, possibly of the same directory. Expanded directories and selection are separate per tree.
- Two trees can watch the same directory, so the app counts the users of a watch: `fs_unwatch` for one tree must not stop the events of the other.
- A single click in the panel replaces the preview tab of the focused group, which may be a terminal tab opened by a single click. Only the view closes; the terminal keeps running.
- `EditorTabs.openPreview` pins its tab today; the panel needs to open a file preview unpinned.
- The panel takes width from the editor area, so its width has limits ([#1424](https://github.com/GravionLabs/poimen/issues/1424)).
- This ADR changes no code and no protocol. #1424, #1425, #1426 and #1427 implement it.

## Alternatives

- **(a) Panel tree only, the pane editor opens files from it.** One tree on screen and less to build in #1402. But the panel follows the active space, while a pane editor is bound to its pane's root: with another root the panel cannot offer that editor's files, unless it follows the focused pane editor and then no longer shows the space. A hidden panel would leave the pane editor without navigation, and #1400 asks for a tree of the pane's root. Rejected.
- **(c) No panel.** Nothing to build beyond #1400 and the editor area keeps its width. But files need a pane editor first, changed files and checks stay in the Changes and GitHub tabs, and Feature #1422 would be closed. Rejected.

## Amendment (#1562)

The panel is called **Project** in the UI (code ids keep `space-panel`). A small activity bar at the right window edge (`hx-activity-bar` `side="right"` `size="small"`, slot `activity-end` of `hx-app-shell`, helix 22.15.0) is always visible and replaces the toolbar button; its item toggles the panel like the left bar. `toggleSpacePanel` and Mod+L stay.

Amendment (#1632): the sections are not stacked. The panel shows one view (Files, Changes or Checks) at a time, filling its height; the rail has one item per visible view, a click shows that view and a click on the shown one collapses the panel. Mod+L opens the last shown view; palette commands "Toggle Project Files/Changes/Checks" act like the rail items. The chevron headers and the collapsed state are gone.
