# App shell, tabs and order

Read before you touch the app shell, the split tab, the tab strip or the order of spaces and tabs.

- `hx-app-shell` owns the sidebar splitter and only reports changes; the app persists them.
  The activity bar still selects through `UiState`, so the shell's own `activeId` is unused.
  The shell only hides the sidebar slot, so the sidebar view also sits inside an `@if` on the collapsed state.
- A narrow window gives way through what the app binds to the shell (`core/shell-fit.ts`), never through `UiState`.
  The bound sidebar width must equal what the shell shows: a splitter push against the narrow limit otherwise leaves the shell's model away from the binding, and a wider window does not restore the saved width.
- `split-layout` takes decorator `@Input`s for the specs.
  A divider drag sends only the latest ratio per split while a request is in flight.
- Hidden terminal views stay mounted for a short time, so switching back needs no new attach.
  A hidden view still holds its controller until it expires.
- Other tab views are destroyed on a tab switch, with their component state.
  What a user typed or chose there belongs in a root service keyed by what it is about, in memory only.
- The server holds a prompt draft per attached stream and drops it on detach.
  A kept prompt text therefore guards its agent against hibernation only while a stream of the terminal is open; the app tells every new stream again.
- The tab strip activates a tab on `pointerup`, so a drag never switches tabs.
  A keyboard click has `detail` 0.
  Tabs never move during a drag, only an insertion bar is drawn.
  A tab opened in the background is revealed only after the pointer leaves the strip.
- The most-recently-used switcher's actions are in `TERMINAL_KEYS`, so a focused terminal yields them and xterm does not forward the Tab.
  Its `Ctrl` is literal on macOS too.
  `nextTab` and `previousTab` stay positional.
- Space order, tab order and pins are UI state, never pane state.
  `orderSpaces` and `orderTabs` in `core/snapshot.ts` are the only places that order them, so every list agrees.
  Dragging is off while a filter is active.
  A pinned worktree head brings its members along.
  Remote spaces cannot be pinned.
- What runs at the start lives in services that `App` starts, so it is tested without the app.
  `App` starts them in its constructor, which makes their effects run in the order of the calls, before the first read of the store.
