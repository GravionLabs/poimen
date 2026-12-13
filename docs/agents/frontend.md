# Frontend shell

Angular app structure, tab layout, terminal search and sidebar order.
Read before you touch these areas.
Notes on a change go here, not in `AGENTS.md`.
The UI rules (buttons, tooltips, menus, dialogs, feedback, forms) are in the [UI style guide](../STYLEGUIDE.md); this file says how they are wired and checked.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0001](../adr/0001-frontend-stack.md): frontend stack: Angular 22 and helix-ui, and when a component goes there.
- [ADR 0002](../adr/0002-color-schemes.md): color schemes: bundled and imported, a derived chrome, the `colorSchema` setting.
- [ADR 0007](../adr/0007-plugin-system-with-sandboxed-worker-and-view-contexts.md): plugins in a sandboxed worker and view contexts.
- [ADR 0010](../adr/0010-terminal-panel-for-shells-in-the-app.md): terminal panel for shells, agents in editor tabs, placement is a server-owned tab field.
- [ADR 0019](../adr/0019-agent-scripts-format-and-runner.md): agent scripts: Markdown with frontmatter, listed tools only, trust per file.
- [ADR 0022](../adr/0022-first-run-setup-without-network-calls.md): first-run setup: skippable local steps, no network call of its own.
- [ADR 0023](../adr/0023-space-panel-on-the-right-beside-the-pane-editor.md): space panel on the right (Files, Changes, Checks) beside the pane editor.
- [ADR 0024](../adr/0024-edit-files-in-poimen-with-codemirror-6.md): edit files with CodeMirror 6: explicit save, writes only inside space directories.
- [ADR 0028](../adr/0028-user-defined-status-of-a-space-and-a-space-board.md): user-defined status of a space and a board of lanes; no automatic GitHub moves.
- [ADR 0032](../adr/0032-browser-pane-for-agents.md): browser pane for agents: CDP to an installed browser over a pipe.

## Notes

- `src/app/tab-layout/` (#514): the editor tab of a split tab (poimen backend, `Tab.root` a split) renders one `terminal-view` per leaf through nested `app-split-layout`s (`src/app/ui/split-layout/`, an `hx-splitter` between two panes) (direction and ratio from the tree; decorator `@Input`s for the specs).
  A divider drag emits `ratioChange` with the `split_id`; `PaneActions.resizeSplit` sends `tab_resize_split` (`Backend::resize_split`, `tab.resize_split`; only the latest ratio per split while a request is in flight).
  Focus: click, or Alt+arrows (`cycleFocus`, tree order), kept in `App.leafFocus` and sent as `tab_focus` (`Backend::focus_tab`, `tab.focus`); only the focused leaf gets the wanted mode, the others observe.
  Context menu of a leaf: split right/down, close pane (through `PaneActions`).
  Each leaf keeps its own stream and size.
- Hidden terminal views (#978): `terminal-view/hidden-views.ts` (`HiddenViews`) decides which pane views of a group stay mounted.
  `app.html` renders one `app-terminal-view` (or `app-tab-layout` for a split tab) per `viewIds(group)`, tracked by pane id so the instance survives a switch, and `[hidden]` (`display: none` in `app.css`) when it is not the active tab.
  A view hidden by a tab switch keeps its xterm and stream for `HIDDEN_VIEW_MS` (30 s), at most `HIDDEN_VIEW_LIMIT` (3) hidden at once over all groups, the one hidden longest ago first; coming back shows it without a new attach.
  After that it is destroyed as before (stream closed, xterm disposed).
  A hidden view still holds its controller until it expires.
- File path links (#1003): `terminal-view/file-links.ts` (`findPaths`: `path`, `path:line`, `path:line:column`, quoted paths with spaces, `~/` and Windows paths, no URLs; `fileLinkProvider`, an xterm link provider for one buffer line, so a path wrapped over two lines is not found) asks the `resolve_file_links` command (`editor.rs`: relative to the pane's `foreground_cwd || cwd`, only existing files, plus the git root and the path in it) and links only what exists.
  Cmd+click (macOS) or Ctrl+click opens the external editor (`ExternalEditor`) at the position; a file that is changed against the base (`changes_list`) opens an `app-context-menu` instead with "Open in editor" and "Show in Changes" (`EditorTabs.openChanges(root, file)` sets `changesFocus`, which the `Changes` service of that tab selects).
  No links on a pane of a remote machine (`offersFileLinks`).
  `FileLinkActions` holds the actions.
- Recent tabs (#1006): `recent-tabs/` (`app-recent-tabs`, mounted in `app.html`) keeps a most-recently-used order of `EditorTabs.activeId` (not changed while switching) and listens on `window` for `recentTab`/`recentTabBack` (default `Ctrl+Tab`/`Ctrl+Shift+Tab`, literal Ctrl also on macOS).
  The first press opens a list of the tabs of all groups and selects the next; further presses step (wrapping); releasing the modifier of the chord activates it, Escape or a window blur cancels.
  These two actions are in `TERMINAL_KEYS` (`core/shortcuts.ts`), so a focused terminal yields them like a Cmd shortcut and xterm does not forward the Tab.
  `nextTab`/`previousTab` stay positional.
  Pure helpers in `recent-order.ts`.
- Terminal search (#714): `src/app/terminal-view/search.ts` (decoration colors from the `--term-*` tokens, match label, `TerminalSearch` hub that opens the bar of the terminal view that last had the focus and forgets a destroyed one, so the Settings view keeps its own Cmd/Ctrl+F); `terminal-view` loads `@xterm/addon-search` (pinned) and shows the bar per view; shortcut `find` (`CmdOrCtrl+Shift+F`; macOS through the Edit menu item, elsewhere the view's key handler) and palette "Terminal: Find". xterm searches what it holds: the attach snapshot plus later output.
  The bar sits above xterm's layers (`z-index`), its field shrinks and the controls wrap in a narrow pane (#1561; `e2e/terminal-search.spec.ts` measures it).
- First-run setup (#1443, [ADR 0022](../adr/0022-first-run-setup-without-network-calls.md), which says what each step may write): `onboarding/` (`Onboarding` service: steps, resume, finish; `OnboardingDialog` in `app.html` calls `startIfDue`; one component per step; the `notifications` step, #1497, writes `sounds.blocked`/`sounds.done` through `SettingsStore.setSound`).
  `UiState.setupDue` is decided from the state as loaded (`core/onboarding-state.ts`), so a UI state a test or a screenshot run starts from needs `defaultsSeeded: true` or setup covers the app.
  `HooksDialog` is hidden while setup is open and in a run in which it opened by itself; the integrations step uses the same `HooksOffer` and `hooks-dialog/hooks-info`.
  Backend: `src-tauri/src/setup_checks.rs` (`local_check`: `machine.check` of the local server; `setup_agents`: the detection of `seed_space_defaults` and the seeded `spaces.layout` per agent; `templates::is_seeded_layout` also accepts the reordered layouts the agent step writes).
  Reopen: palette "Open Setup", Settings › General › Setup, native menu Help › Open Setup (#1445; `src-tauri/src/app_menu.rs`, item ids are the palette command ids and reach `App.run` as `menu` events).
  e2e: `e2e/onboarding.spec.ts`.
- Start page (#1444): `start-page/` (`app-start-page`) fills the editor area when the first snapshot is read (`SpacesStore.loaded`), neither this Mac nor a machine has a space and no tab is open.
  "Add repository…" picks a directory and opens the space dialog on it, "Start task from issue…" picks one and calls `TaskStarter.start`, "Set up agents" opens Settings, Server (hooks and MCP entry), "Command palette" opens the palette.
  The sidebar says "No spaces yet" without local spaces and "No matching spaces" only when the filter hides all of them.
- Tab order in the sidebar: `UiState.tabOrder` (`tab_id`s per `space_id`, `core/ui-state.ts`) is the user's order of the tabs of a space; `orderTabs` (ids of the order first, new tabs by number) is applied in `buildTree`/`buildSpaces` of `core/snapshot.ts`, the only places that list tabs of a space, so pane rows follow it; `SpaceActions.reorderTabs` writes it from a drag in `sidebar`; `spaces-store.ts` prunes closed tabs and spaces on every snapshot read; drag is disabled while a filter is active.
- `src/`: Angular 22 (standalone components, signals) on helix-ui, built with `@angular/build` (`angular.json`), tested with Vitest.
  `src/app/core/` is the Tauri bridge and state: `tauri.ts` (the only `invoke`/`listen` caller), `snapshot.ts` (the neutral model of spaces, tabs and terminals, pure helpers), `backend.ts` (events, stream records, version labels, agent kinds), `spaces-store.ts` (`SpacesStore`: snapshot signals, debounced re-read), `terminal-stream.ts` (opens a stream with a `Channel`; streams deliver PTY bytes as `bytes` records, no early-frame buffering).
  `src/app/terminal-view/` wraps xterm.js for the active editor tab (`core/editor-tabs.ts` holds tabs, preview/pinned and mode; `src/app/ui/helix-candidates/tab-bar/` is the generic tab bar, a helix-ui candidate); `src/app/sidebar/` shows the spaces as cards (`app-space-card`; `src-tauri/src/git.rs` answers the read-only `repo_info` command with branch and worktree per directory); the view rail is `hx-activity-bar` of helix-app fed by `core/activity-items.ts` (`ACTIVITY_ENTRIES`, `activityItems`, `tabOf`; SVG templates in `app.html`);
its highlight follows the active tab view, else the sidebar view (`activeActivityId`, #1820); `src/app/notifications/` is the notification center view over `core/notification-center.ts` (in-memory list fed by `Attention` status changes); `core/ui-state.ts` holds persisted UI state (sidebar width/collapsed), never pane state.
  Space order: `UiState.spaceOrder` (`space_id`s) is applied by `orderSpaces` in `core/snapshot.ts` (stored ids first, new spaces by number, closed ones pruned on snapshot reads); `SpacesStore.tree`/`spaces`/`orderedSpaces`, `neighbourSpace` and the sidebar all read it, `SpaceActions.reorder`/`shift` change it (drag and drop in the sidebar, off while a filter is active; palette "Move Space Up/Down").
  Pins (#710): `UiState.pinnedSpaces` (`space_id`s, pruned with `pruneSpaceOrder`) is the fourth argument of `orderSpaces`, which puts pinned spaces first in every sort mode (a pinned worktree head brings its members, a pinned member is first among its siblings); `SpaceActions.setPinned`, space menu "Pin space"/"Unpin space" (local spaces only) and palette "Pin Space"/"Unpin Space".
  `core/attention.ts` keeps in-memory UI marks derived from agent statuses: a pane that turns blocked while not viewed rings on its tab and sidebar row, one that turns done while not viewed counts as unread (workspace rows sum their panes); viewing the tab (active tab of a group) clears both.
  Viewed (#1030) also needs `core/presence.ts` `Presence.present` (window visible and focused, pointer, key (capture phase, xterm stops keydown) or wheel input within `PRESENCE_MS` = 60 s): an agent that finishes in an on-screen tab while the user is away is unread, and the marks clear on the first input after the return, not on focus.

- App shell (#930): `app.html` is one `hx-app-shell` of helix-app (slots `toolbar`, `activity`, `sidebar`, `status`; the editor area and the bottom panel are the default slot,).
  The shell owns the splitter (limits `SIDEBAR_MIN_WIDTH`/`SIDEBAR_MAX_WIDTH`, step 10, Shift 40) and reports through `sidebarChange` to `App.onSidebarChange`, which persists via `UiState`; the activity bar still goes through `UiState.selectView`, so the shell's own `activeId` is unused.
  The sidebar view sits inside `@if (!ui.sidebarCollapsed())` because the shell only hides its slot.
  `app-toolbar` is a wrapper (`display: contents`) around `hx-app-toolbar` (26 px, `windowButtonsInset` off) with the Output and theme buttons in `slot="end"`.

## Status bar (#931)

`app-status-bar` renders `hx-status-bar` (helix-app) in the `status` slot of the shell; every entry is an `hx-status-item` (`kind="button"` for actions, `tone` for warnings and errors, no CSS classes of poimen for them).
The bar is not a live region: only items whose value changes by itself set `[announce]="true"` (connection, run summary, limits, waiting, notices, update progress).
An `@if` block projects only with a single root element, so every item has its own `@if`, and the update switch sits in `<ng-container ngProjectAs="[slot=end]">`.
A boolean input needs a binding (`[announce]="true"`): the bare attribute is the empty string.
The update details stay a `position: fixed` section until the updater PBI moves them into the item popover.

## Limit state (#1512)

`core/claude-limits.ts` reads `limits_get` per server (this computer's and each connected machine's) at start and on its `limits.changed`; the app asks no usage endpoint, and `usage.claude` off only hides the status bar item.
A paused terminal (`Terminal.paused`) shows `ui/pause/pause-icon` in its tab, sidebar row and space header and `ui/pause/pause-banner` (Continue, `limits_release`) above its terminal; the mark comes and goes with the snapshot.

## Sidebar cards (#934, #1111)

The sidebar renders `app-space-card` (`src/app/sidebar/space-card.*`) per node of `spaceNodes`; it is the only layout (#1111): the tree, the `split` layout with its Agents section and the `sidebar.layout`/`sidebar.agents` settings are gone, and an old value of either key in a config is ignored without a warning.
The `⋯` button and a right click ask `Sidebar` for the context menu of the space or pane.
Collapsed cards are `UiState.collapsedCards`, pruned in `SpacesStore.refresh`.
The component uses decorator inputs because the specs run without the compiler transform, and specs that override the `Sidebar` template call `inlineSpaceCard()` (`space-card.mock.ts`).
The console TUI has its own tree and is not part of this.
Card states (#935): the card reads the signals of `Sidebar` (attention, unread, rebuild marks).
It rings as a whole (`.card.attention`, text on the tint uses the `-on-active` tokens, checked in `sidebar-contrast.spec.ts`) while a pane of the space is in `Attention.attention`; the header carries the pin mark, unread count, the longest silent mark, the rebuild marks (`SpaceRebuild.marks`, only for a space without terminals) and "Closing…"; the status dot is the aggregate, so a collapsed card shows the most urgent one.
Double click on a space or terminal name renames inline (`SpaceActions.rename`, `PaneActions.rename`; Enter saves, Escape cancels, a failure keeps the input).
Organization (#936): the card list is `nodes()`, so grouping (`sidebar.groupWorktrees`), pins, sort and filter come from `orderSpaces`/`filterSpaces` and the card never sorts; a linked worktree's card has `.member` (indented).
A filter shows a card expanded without touching `collapsedCards`.
Drag and drop reuses the `Sidebar` handlers (`dragStart`/`drop`, `tabDragStart`/`tabDrop`): the card forwards the DOM events and gets `spaceDraggable`/`tabDraggable`/`dragMark`/`tabMarks`; off outside `manual` sort and while a filter is active.
Pin/Unpin is in the shared `⋯` menu.
Keyboard and ARIA (#937): `.cards` is a `tree`; the card header (`.title`) and each row are `treeitem`s (`aria-level` 1 and 2+depth, `aria-expanded` on headers, `aria-selected`) carrying `data-nav` (space id or terminal id); `card-nav.ts` is the pure part (`cardItems` in display order, `cardNav` key to target, `tabStop`), `Sidebar.onCardKey` applies it (Up/Down/Home/End, Right/Left expand/collapse or step in/out, Enter opens a row or toggles a header; keys with a modifier, buttons and inputs are left alone so the window shortcuts work).
Remote machines (#938): the machines section renders each space of `SpacesStore.remoteSpaces(machine)` (`remoteTree` with pane rows) as an `app-space-card` built by `Sidebar.remoteNodes` (`spaceNodes`).
A card gets `blocked` = `Machines.blockedReason` of its machine: greyed (`.offline`), `+`, close and `⋯` disabled with the reason as tooltip, rename and menu inert; a remote card has no configure button, no overview on header click, no pin and no drag; ids are qualified (`<machine>::<id>`), so the fold state in `collapsedCards` is under the qualified id (pruned with the local and remote space ids; `keptCardIds` keeps the marks of a machine that lists no space yet).
Origin (#1074): `SpaceCard.origin` puts an `.origin-mark` svg (`role=img`, `aria-label` `This computer` / `Machine <name>`, tooltip adds the `blocked` reason, muted on an `.offline` card, not a button) in the header and the label into the card's accessible name; a machine card also gets a 3px stripe (`.card.origin::before`, inside the border so the `.member` indent stays) in `--origin-<n>` (`styles.css`, six tokens, `n = originColor(name)` a hash of the machine name; 3:1 checked in `sidebar-contrast.spec.ts`).
No machine configured: no symbol on any card.
Roving tabindex: only `Sidebar.cardStop` has `tabindex=0`; the action buttons of a header and the buttons in a row are tabbable only while their header/row is the stop, the fold button never (the header's `aria-expanded` covers it).

## Component templates (#1051)

Every component under `src/` (outside `*.spec.ts`) has its template in a sibling `.html` file (`templateUrl`), so the ESLint template and accessibility rules see all of them; inline `styles` are fine.
oxlint fails on an inline `template:` in a `@Component` outside spec files (`poimen/no-inline-template` of `scripts/lint/oxlint-plugin-poimen.mjs`, proved by `src/testing/lint-probe.spec.ts`); test hosts in spec files keep inline templates.
Specs run with JIT and without the Angular resource transform, so `vitest.config.mts` inlines a `templateUrl` as `template` when Vitest loads a component (`styleUrl` is not inlined: specs still override it).

## Lint and format (#1052)

`pnpm format` and `pnpm format:check` run oxfmt (`.oxfmtrc.json`; `src/app/**/*.html` as Angular templates).
`pnpm lint` runs oxlint on the TypeScript (`.oxlintrc.json`, migrated from the former ESLint rules, the Angular class rules through `@angular-eslint/eslint-plugin` as an oxlint JS plugin, poimen's own rules from `scripts/lint/`; type-aware through `oxlint-tsgolint`: floating and misused promises and `await` of non-promises are errors, `restrict-template-expressions` and `no-base-to-string` warnings) and then ESLint on the `.html` templates only (`eslint.config.mjs`), because oxlint cannot parse Angular templates.
Suppress a TypeScript finding with `// oxlint-disable-next-line <rule>`, a template finding with `<!-- eslint-disable-next-line <rule> -->`.
JS plugins are alpha: oxlint, oxfmt and the plugin are pinned to exact versions, and `src/testing/lint-probe.spec.ts` lints the deliberate violations of `src/testing/lint-probe/` (left out of `pnpm lint` and the build) and expects every rule id.
Then Stylelint runs the helix-lint preset (`@gravionlabs/helix-lint`, `stylelint.config.mjs`) over `src/**/*.css`, and ESLint adds `helix/no-raw-control` (no native `<button>`, `<input>`, `<select>`, `<textarea>` or `<progress>` without a Helix directive); the same CI step (`pnpm lint`) fails on a new one (#1367).
Exceptions are in `scripts/lint/helix-allow.json`, one entry per `files`/`rules` with a `reason`; `helixAllow` throws without one, so `pnpm lint` fails.
Prefer migrating the file and deleting its entry.
The probe also holds a raw control and a hard-coded color.
Not covered by oxlint: `no-octal` (a syntax error in TypeScript modules anyway) and `no-useless-assignment` (nursery in oxlint, reports a false positive on a class field initializer).
The reformat commit of the switch is listed in `.git-blame-ignore-revs` (`git config blame.ignoreRevsFile .git-blame-ignore-revs`).

## Space card header (#1075)

- Line 1 of a card: origin symbol, repository color mark, status dot (`role="img"`, tooltip and `aria-label` carry the state), name, badge, and the actions `+` and `…` (shown on hover, focus inside the card and on the card of the open terminal).
  The state word is shown only for `blocked` and `error`.
  It only takes the width the name leaves (`.head .state`, zero basis; the full word is the tooltip when cut, #1560; `e2e/sidebar-card.spec.ts` measures it, jsdom cannot).
  Gear, close, pin, copy path and details are entries of the `…` menu (`sidebar/card-menu.ts`).
  `spaceMenuGroups` (`sidebar/sidebar-menu.ts`) orders the space menu by id in four groups: the actions without a heading (New pane, New space, New worktree space, Resume session), "Repository" (Show changes, Start task, Clean up, Open in editor, Copy path, Change color; "Folder" with only editor and path outside a repository), "Space" (Configure, Rename, Pin, details) and "Close space" alone at the end (#1778).
- Repository color mark (#1433): a bar (`.repo-mark`) on a card whose space directory has a git `common_dir` (`SpaceNode.repo`; so none outside git and none on a machine's card, whose repos are not read).
  `core/repo-color.ts` derives it from a hash of the common dir over the six `--origin-<n>` tokens (the same palette as the machine stripe, contrast checked in `sidebar-contrast.spec.ts`); `spaceNodes` puts it in the node, so the card stays pure.
  "Change color…" of the space menu opens a second menu (`colorGroups`) and writes `repoColors` of the user config (`set_repo_colors`, `src-tauri/src/settings_repo_colors.rs`).
- Line 2 (details): chevron, branch (cut in the middle: `middleParts`), directory (only when its last segment differs from the name, cut before the branch), chips right-aligned.
  The chevron and the menu entry hide it per card (`UiState.hiddenDetails`, pruned with closed spaces).
  Hidden, a stub with only the chevron stays so the line can be shown again.
- `DEFAULT_SIDEBAR_ROWS` (`sidebar/spaces.ts`) has the card workspace lines (header: dot, name, state text; details: branch, directory, dirty, sync, PR); a user's own `sidebar.rows.workspace` replaces them.
  The tree defaults, `DEFAULT_CARD_ROWS` and `cardRows` are gone.

## Component fixtures and screenshots (#1020)

Look at a presentational component without Tauri: `pnpm fixtures:list` prints the fixture ids (`<component>/<state>`), `pnpm fixtures:shot <id>` (or `--all`) writes `tmp/shots/<id>.light.png` and `.dark.png` through headless Chromium against the `fixtures` dev server (`ng run poimen:fixtures`, port 1421, entry `src/fixtures/main.ts`; a server that already answers is reused).
Use it after you change the markup or CSS of a component that has fixtures, and read the PNGs, before you start the Tauri app; it is not a test and checks nothing.

- A fixture file sits next to its component, `<component>.fixtures.ts`, exports `Fixture[]` (`src/fixtures/fixture.ts`: id, title, component or a host with projected content, inputs, providers, viewport) and is added to `src/fixtures/registry.ts`.
  Names are states ("danger", "overflow").
  Fixtures use fixed inputs and stub the services (`space-card.fixtures.ts`); a component that needs the backend does not get one.
  Inline templates and any selector are fine in a fixture host (lint exempts `*.fixtures.ts` like specs).
- Start: dialog shell, context menu, space card (header), tab bar, status bar, icons.
- The Playwright setup is shared in `scripts/browser/playwright.mjs` (`withBrowser(target, fn)`: Chromium install, dev server start, light/dark through `prefers-color-scheme`, `outDir()`).
  Whole-app shots (#1109) use it with `TARGETS.app` instead of a second setup.

- Unread mark (#1031): `--status-unread` is derived in `deriveTokens` (`unreadColor`): of ANSI magenta, cyan and their bright variants the one farthest from working, blocked, done and error, moved to 3:1 on the background; `status-colors.spec.ts` checks both in every bundled scheme.
  The dot (tabs, cards, all-tabs menu) and the count badge use it; the name of an unread terminal or space is semibold (`.unread-name`, tab `.unread-label`) and carries a global `.sr-only` "Unread: " text.

- Tab strip (#1032): `ui/helix-candidates/tab-bar/tab-bar-rules.ts`: `tabWidth` shares the strip between 144 and 320 px (set as `--tab-width`; the strip scrolls only when all tabs are at the minimum), `dropSide` picks the edge of the 2px insertion bar (`::before`/`::after`, tabs never move during a drag).
  The active tab is `position: sticky` left and right.
  A tab is activated on `pointerup` (button 0; a keyboard click has `detail` 0), so a drag never switches tabs.
  A tab opened in the background is revealed after `pointerleave` of the strip.

- Icons (#1033): all icons live in `src/app/ui/icon/icon.ts`.
  The tab kinds (GitHub, Runs, Space overview, Changes, Flow, Settings, read-only, input) are outline icons from Lucide (ISC license, <https://lucide.dev>), 24×24, 2px stroke, shown at 16 px; new ones come from Lucide too.
  States (#1430): `pullRequest`, `pullRequestDraft`, `merge`, `pullRequestClosed`, `issue`, `branch`, `folder` and `loader`, which spins and stands still under `prefers-reduced-motion`; Lucide circles and lines are written as paths, the ISC notice is in `icon.ts`.
  `app-icon` is decorative unless it has a `label` (accessible name and tooltip).
  `TabBarItem.icon` and `MenuEntry.icon` carry the icon into the tab, the "All tabs" menu and (as `JumpEntry.icon`) the jump palette.
  An agent tab keeps its status dot.
- Kind icon per pane (#1215): a pane tab shows what runs in it, not the input mode: `core/pane-kind.ts` (`paneKindIcon`, `paneKindLabel`) gives the shell icon (`terminal`: a `>_` prompt in the same rounded square) for a shell, `agent:<monogram>` (a rounded square with one or two capitals, drawn by `app-icon`; poimen's own mark, no vendor logo) for a known kind, a monogram derived from the display name (`derivedMonogram`) for a harness without an entry, the generic `agent` icon when no letters are usable.
  Monograms: `HOOK_AGENTS[].monogram` and `HARNESS_MONOGRAMS` in `core/backend.ts`; `agentMonogram` reads them.
  Read-only adds a small `lock` icon after the kind icon, the tooltip is the kind ("Claude Code · Read-only").
  The kind is `Terminal.hook_agent` (#1314, `poimen_protocol::Terminal::hook_agent_kind`), never `agent`: a program status (OSC 7501, e.g. the deliver loop) names itself in `agent` but the pane stays a shell (tooltip: the program's title, else "Terminal"); a hook agent keeps its badge while a program status is active.
  Monograms are always capitals.
  A fixture of an agent pane that a kind icon reads needs `hook_agent`.
  The "All tabs" menu (`withKindIcons`) and the jump palette use the same icon.
- Model tier (#1397): `Terminal.model` (the hooks' last `AgentInfo.model`, else the `--model` argument; `snapshot_terminal.rs`) goes through the pure `modelInfo`/`modelTier` of `core/model-tier.ts` (family match on Fable and Opus 3, Sonnet 2, Haiku 1; tolerant of provider prefixes, date and `-v1:0` suffixes, `[1m]`; unknown or missing model: no tier, nothing guessed).
  `app-model-bars` (`ui/model-bars/`) draws three bars of rising height after the kind icon of an agent pane tab (`app-tab-head`) and a sidebar pane row: filled for the tier, outlined for the rest, token color only, `aria-hidden`; shells show none.
  The kind label gains model and tier: "Claude Code · Opus 5.5 · large · Read-only".
  A model switch arrives with the next snapshot refresh.
- Agent glyphs in pane rows (#1432): the sidebar rows use `paneRowIcon`: a neutral Lucide glyph per known agent (`KNOWN_AGENTS` in `core/pane-kind.ts`: Claude Code, Copilot, OpenCode, Codex; never a vendor logo), else `paneKindIcon`.
  While the row's status is `working`, `app-icon` `loader` replaces the state dot; the space header and the child records keep their dots.

- Status bar density (#1034): `status-bar/status-density.ts` (`nextLevel`, `densityFlags`) is the pure part; `StatusBar` measures the sum of its `hx-status-item` widths against the bar (`ResizeObserver`, no breakpoints), remembers the width needed at each level and steps down one level on overflow, back up only when the measured wider level fits.
  Order: 1 the limits show the tightest window (`LimitsItem.text`, the full list is `full`), 2 the Runs summary shows mark and count (`shortRuns`, from the `barSummary` text), 3 the Output button, the mode button and `awake` show the icon only (title/aria-label keep the text).
  The connection and "N waiting" never change.
  The bar is `overflow-x: clip; overflow-y: visible; white-space: nowrap` with items `flex: none`.
  Nothing in the status bar clips on the block axis (#1168): the popover of an `hx-status-item` is `position: absolute` above the item, so `overflow: hidden` on the bar hides it; `e2e/status-bar.spec.ts` pins it in a real browser.

- Inline terminal rename (#1035): `PaneActions.renaming` (the terminal id being edited), `renameBusy`, `askRename`, `cancelRename`; the rename dialog of `app-pane-dialog` is gone.
  Double click on the name, F2 on the focused row (`paneEdit.onKey` on the `.cards` tree) and "Rename" in the row or tab menu (`paneAction` -> `askRename`) all set it; the card row (`.edit`) renders the field.
  Enter and blur save, Escape cancels; an Enter with `isComposing` or keyCode 229 (`sidebar/rename-keys.ts`) saves nothing.
  The field is disabled while the call runs; a failure shows `PaneActions.error` inline, keeps the text and refocuses the field.
- Jump palette rows (#1038): a row shows the time since `Attention.changedAt` of its pane ("3m", `shortAge`) and, when the filter matched outside the name, a second line with the field (branch, directory, pull request) and the matched text highlighted (`matchContext` in `core/jump-palette.ts`).
  `JumpPalette.announcement` feeds an `aria-live` status region with the result count.
- Tooltips (#1039): `hx-tooltip` (helix-ui 22.6) replaces `title` on icon-only controls: sidebar header, terminal search, tab labels (`hxTooltipWhenTruncated` when the tab has no own `title`), the awake item.
  `shortcutKeys` (`core/shortcuts.ts`) splits an accelerator into keys and `Keymap.keys(action)` feeds `[hxTooltipShortcut]`, so a config.json override shows.
  Labeled controls (Output, theme button) lost their `title`.
  The `title-attributes` ratchet (`scripts/ratchets/`) holds the per-file count of `title` attributes (it includes dialog `title` inputs); after you convert, run `pnpm ratchets --prune`.

## Space board (#1603, [ADR 0028](../adr/0028-user-defined-status-of-a-space-and-a-space-board.md))

- Board tab (`poimen:board`, `core/board-tab.ts`, `EditorTabs.openPinned(BOARD_TAB)`, palette "Open Space Board"): `space-board/space-board.ts` shows every space of this Mac and of the machines as a card in the lanes of `spaces.board.lanes[]`.
  The backend resolves the lanes (`src-tauri/src/settings_spaces.rs`, `Settings.board_lanes`: `{id, name, color?, suggest?, start}`, the four default lanes without the key, invalid entries warn and are left out, no valid lane keeps the defaults); the app reads them as `Settings.boardLanes` (`core/board-lanes.ts`, no imports so the settings can use it).
  Lane editing: see `settings.md`.
- The rule is the pure `core/space-board.ts`: `spaceCards(allSpaces)`, keyed `(machine, bare space id)` (`cardKey`); `laneOf` puts a card without status, with an unknown lane id or on a read-only machine in the first lane; `orderedCards` lists local spaces first, then each machine in the sidebar's machine order, each by `status_order`, with a write in flight applied; `laneCards(cards, placement, query, held)` filters but never removes a lane and keeps the card being dragged (`held`) until the drag ends; `beforeOf` ranks a drop before the next card **of the same server** only; `suggestedLane` is the "Move to <lane>?" of a lane hint against the pull request of the card (`SpacesStore` cache, read-only, never automatic).
  `status` and `status_order` are on `Space` of the neutral snapshot (`poimen-core::snapshot::Space`); the TS `Space` type is not widened (`snapshot.ts` is at its line limit), `space-board.ts` reads them as `PlacedSpace`.
- One write path: `core/space-board-move.ts` `SpaceBoardMove.move(card, lane, before?)` calls the Tauri command `space_set_status` (`src-tauri/src/space_status.rs`, routed by the qualified space id, `before` only when of the same machine; `Client::set_space_status`) and nothing else.
  The card shows in the new lane at once (`overrides`), a failed write removes the override, keeps the message in `error` and shows a toast (`SpaceActions.fail`).
  Drag (native drag and drop, `SpaceBoard.dragStart`/`drop`), the card menu "Move to…" (`app-context-menu`, right click, Menu key, Shift+F10 or the button), Alt+Arrow keys (Left/Right lane, Up/Down place) and the palette ("Move Space to <lane>" for the space of the active pane, `SpaceBoardMove.moveSpace`) all end in `move`.
- A machine whose server answers `unknown_method` (the command returns the text `unknown_method`, `space_status::UNKNOWN_METHOD`) is read-only for the session: `SpaceBoardMove.blockedReason` names the missing server version (the app's), its cards sit in the first lane and are not draggable.
  An offline machine (`Machines.blockedReason`) dims its cards (`.offline`) and blocks them the same way.
- A card shows the agents of the space in their own list under a dashed rule with their hook status; the space status is the lane.
  Specs: `core/space-board.spec.ts`, `core/space-board-move.spec.ts`, `space-board/space-board.spec.ts`, `core/settings.spec.ts`, `core/command-palette.spec.ts`; Rust `settings_spaces.rs` tests, `poimen_backend_terminal_tests.rs`.

## Agent board (#1369)

- Agents tab (`poimen:agents`, `EditorTabs.openAgents`, activity bar entry "Agents", palette "Open Agents", shortcut `openAgents` `CmdOrCtrl+Shift+B`, View menu): `src/app/agent-board/agent-board.ts` shows every agent terminal of `SpacesStore.all()` (this Mac and the connected machines) as a card in four lanes.
  The rule is the pure `core/agent-board.ts` (`laneOf`, `boardLanes`): only a pane with `hook_agent` is a card (a shell, also one with only a program status, is not); `blocked` and `error` are Needs you, `working` is Working, `done` is Done until acknowledged and then Idle, `idle` is Idle, an unknown status (a machine that is not connected) has no card.
  A `done` with a warning stays in Done.
  A card is sorted by when it entered its lane, newest first: `agent_status_since`, for a seen `done` the `agent_seen_at`.
  The board keeps no state; snapshots are authoritative and events only invalidate them.
- Seen: the server owns it (`terminal.mark_seen`, `AgentInfo.seen_at`, snapshot field `agent_seen_at`; seen while `agent_seen_at > agent_status_since`, so a new turn is unseen again without a reset).
  `core/agent-seen.ts` (`AgentSeen`, called from `App` next to `Attention.observe`) asks for it once per finished turn for a `done` agent in a tab the user is looking at (`viewedPanes`, so presence counts); the command is `pane_mark_seen` (`pane_commands.rs`, routed to the machine of a qualified id).
  Opening a card's pane is the way to see it.
- Search, chips and stale (#1372): the field above the lanes matches every word against space, repository, agent, terminal name, the last message (the question of a blocked agent) and `#<pr>` (`matchesFilter`, `filterLanes` in `core/agent-board.ts`); the chips Space, Repository and Machine (each group shows its name, which also labels the group) are `UiState.agentBoardChips` (per window, `core/agent-board-chips.ts`), the query is not kept.
  `openAgents` asks `AgentBoardFocus` to focus the field.
  The repository and PR of a card come from `SpacesStore.repos`/`pulls` by the pane's directory.
  A Working or Needs you card shows "no update for N min" from the server's `agent_silent_since` (`agents.silentAfter`; no client setting).
  A terminal with `ended` is Idle.
- The count per lane is the tooltip and accessible name of the activity bar entry (`activityItems(icons, labels)`, `laneCounts`).
  Specs: `core/agent-board.spec.ts`, `core/agent-seen.spec.ts`, `agent-board/agent-board.spec.ts`; the server side `poimen-server/tests/mark_seen.rs`.

## Agent scripts (#1093)

- Scripts tab (`poimen:scripts`, `EditorTabs.openScripts`, activity bar entry "Scripts"): `src/app/scripts/scripts-view.ts` lists the project scripts and the user scripts of ADR 0019.
  It never parses a script: `src-tauri/src/scripts.rs` reads them with the runner's library (`agent-scripts`, a git dependency pinned to a tag; its source is the only entry of `[sources] allow-git` in `src-tauri/deny.toml`).
  `scripts_list` answers with both directories, the library's reasons for an invalid file, the hidden user scripts (what `dir::list` drops from the merged list) and the trust of each project script.
- Focused space: `focusedScriptSpace` (`core/scripts.ts`) takes the space of `EditorTabs.lastSpaceTab` (the last active pane, flow or space overview tab), else of the active tab of a group, so the Scripts tab keeps its space while it is active.
  A space of a machine lists that machine's project scripts through its server (#1097, `scripts_remote_list`, read-only, no user scripts; see `remote-machines.md`).
- Reload: the view calls `scripts_watch`/`scripts_unwatch` for its space directory and reads again on the `scripts` event; there is no reload button, so the error state has none either.
  The watch follows a script directory that does not exist (yet) through its ancestors and ignores access events (reading would reload forever).
- Editor (#1315): a script title opens `app-script-editor` in place of the list; "New script" creates one from a template.
  `ScriptEditorState` (root service) holds the drafts by path, so unsaved text survives a reload of the list, leaving the tab and opening another script.
  The text is the only state: the form reads and writes it with `script-doc.ts` (the `yaml` document API keeps comments, unknown keys and the prompt), "Advanced" edits it raw.
  The form never validates; a save does, with the library, and `script-errors.ts` puts each error at the control of its key (else above the form).
  Drafts use `\n`; a save restores CRLF.
- Conflicts: a save sends the file as last seen (`base`), and `scripts_save` answers `changed` instead of writing when the disk differs.
  The same "Changed on disk" (Reload / Keep mine) appears when a `scripts` event or reopening the tab finds a difference.
  Events come only from the watched (focused) space; a draft of another space is checked when shown and on save.
- Writes (`src-tauri/src/scripts_edit.rs`): `scripts_read`, `scripts_save`, `scripts_create`, `scripts_duplicate` and `scripts_delete` take a place (`project`/`user`) and a plain `*.md` file name; paths with directories and links that leave the script directory are refused.
  Only a save trusts (`poimen_core::script_trust::trust_script`); create, duplicate and delete forget the entry of the path.
  A copy gets the `name` of its new file.
  A remote space has no directory, so only the user directory can be written.
- Run (#1094, ADR 0019 "poimen as a host"): `ScriptRuns` (`core/script-runs.ts`) starts a script from the palette (`Script: <name>`, `agentScript` entries of `ScriptEntries`, read when the palette opens for the same focused space as the tab; a remote space's run is `scripts_remote_run`, #1097) and from the Run button of a row.
  Declared inputs open `app-script-inputs-dialog` first (hosted by `app-command-palette`; required inputs are checked, Cancel starts nothing); then `scripts_run` (`scripts_run.rs`: one read, trust, argv: `agent-scripts run <path> --expect-sha256=<hash> --dir=<dir> --input=k=v --file=<f> --selection-file=<tmp>`, never through a shell) opens a pane named after the script through `Backend::create_program_terminal` (placement `panel`, which the server keeps as a request until ADR 0010 is built).
  An `ask` answer shows the script variant of `app-trust-dialog` (frontmatter and prompt of that read).
  `{file}` and `{selection}` come from the active file preview tab: `PreviewSelections` (`core/preview-selection.ts`) is fed by `app-source-view`; `runBlock` gives the reason a palette entry or Run button is disabled ("needs an open file", "needs a selection").
  The end is the `terminal.exited` event of that pane: `runEnd` words the exit code (0, 2, 3, 4, 5, 6, 130 and 143) and `NotificationCenter.recordScriptRun` adds one entry that opens the pane; no toast.
  A missing runner (`agent_scripts_program` lookup) fails the start with a toast and starts no pane.

## UI end-to-end tests (#1156)

`pnpm e2e` (`playwright.config.ts`, tests in `e2e/`) runs the app in headless Chromium against the demo build (`webServer` starts `ng run poimen:serve:demo`, port 1422; a server that already answers is reused locally) in two projects, `light` and `dark`, with a fixed clock (`page.clock.setFixedTime`, same `TIME` as the screenshots), reduced motion and a 1280×800 window.
It sees what Vitest cannot: real layout, focus, keys, dialogs.
CI runs it on pull requests (job `e2e`, Chromium only, advisory; the HTML report and traces are an artifact on failure).

- **Demo variant** (`openDemo`): the fixed, rich data of `src/demo/poimen/`.
  Use it for smoke tests of whole views (the app starts, sidebar, Runs, palette, settings open) and for the screenshots.
  A test ends with `expectNoFailures(page)` (no entry in `window.__demoFailures`) and `expect(errors()).toEqual([])` (no `pageerror`, no `console.error`).
- **Fake variant** (`openFake(page, answers)`, `createFakeBackend` in `src/demo/kit/fake.ts`): answers only the fixed values the test gives (`e2e/fake-base.ts` has `startup()`, what the app calls at start, and a one-terminal `SNAPSHOT`), fails any other command by name, and logs every call.
  Use it for interaction tests: click, then assert the call (`calls(page)` returns `{ command, args }` in order, `clearCalls(page)` forgets them).
  Replace an answer or push an event at runtime with `page.evaluate(() => window.__demo!.set("snapshot", …))` and `window.__demo!.emit(event, payload)`.
  It never talks to a real `poimen-server`.
- **Variant per test, one build**: `src/demo/tauri.demo.ts` reads `?backend=fake` and then builds the fake from `window.__demoFake`, which `openFake` sets with `addInitScript` before the app starts; without the parameter it is the demo.
  Every `DemoBackend` keeps `calls[]` (`window.__demoCalls`) and `window.__demo`.
- **A new command needs a demo answer**: a command the app invokes in a view the e2e opens must be answered in `src/demo/poimen/demo.ts` (`backend.fixed` or `backend.answer`), or the demo run fails with `UnansweredCommandError`.
  The `demo-answers` ratchet fails for a new unanswered command (baseline: `scripts/ratchets/baselines/demo-answers.json`, only shrinks).
- **Add a test**: put it in `e2e/<area>.spec.ts`, open with `openDemo` or `openFake`, use the step helpers of `scripts/screenshots/views.mjs` (`ready`, `openPane`, `terminalShows`, `button`; re-exported by `e2e/support.ts`, shared with the screenshots, never copied), wait on conditions (`expect(...).toBeVisible()`, `expect.poll`, `page.waitForFunction`), never on time (`pnpm ratchets` forbids `waitForTimeout`).
  A dialog test follows `ui/dialog-shell/dialog-contract.ts`: focus inside on open, Escape closes, the focus returns to the opener.
  A command the fake lacks fails with its name: add its answer to the test.
- **Accessibility scan** (#1920): `expectAccessible(page, "<screen>")` (`e2e/a11y.ts`) runs axe on what the page shows and fails on a violation of impact `serious` or `critical`.
  A new screen gets a name in `SCREENS` and one call in the test that opens it.
  `e2e/a11y-baseline.json` freezes the violations of the introduction: key `<screen>:<rule id>`, value the number of elements per theme.
  It only shrinks: more elements fail, and fewer fail as stale until the number is lowered (an entry without elements is removed).
  The scan covers the whole page, so a violation in the sidebar shows on every screen with the sidebar.
- Out of scope: a real `poimen-server` or the built Tauri app (#961), screenshot comparison, other browsers.

## Buttons: colors and usage (#844)

Rules: [style guide](../STYLEGUIDE.md).
`src/styles.css` maps helix's button tokens onto the derived chrome (`--app-action*`, `--app-danger-text` from `deriveTokens`); `src/app/ui/button-contrast.spec.ts` checks every variant and state in every bundled scheme.
A new `<button>` without `hx-button` fails: in a template `helix/no-raw-control` (`pnpm lint`), in TypeScript (also one built with `createElement`) the `raw-button` ratchet; an `hx-list-row` button is a row and passes.
The exceptions are in `scripts/lint/helix-allow.json` (backdrops, menu items, the notification row, the tab strip; per file, with the reason) and in `scripts/ratchets/baselines/raw-button.json` (CodeMirror widgets, a test helper; reasons in `check-raw-button-ratchet.mts`).
Buttons on special surfaces (toolbar, terminal search bar, explorer tree row) are `hx-button` with the surface's colors and height set in the component CSS.
A progress bar is `hx-progress-bar` with `[showValue]="false"` and an `[ariaLabel]`; its height is `--h-progressbar-height`.
Reference surfaces: settings Appearance and the hooks dialog.

## Toggle and select buttons (#1831)

A set `hx-toggle-button` and the chosen option of an `hx-select-button` have an accent tint and an accent border everywhere; the solid accent stays the primary action's.
`src/styles.css` sets the `--h-togglebutton-*` tokens once (both controls read them) and the few rules tokens cannot express: hover of a set toggle, the left border of a chosen option, the border of a disabled set one.
A component overrides none of them.
`src/app/ui/toggle-contrast.spec.ts` checks every bundled scheme and the default look.
A filter that is neither (a `button[hx-button]` or an `hx-select`) gets the class `app-filter-set` while it is set (#1832): one rule in `src/styles.css`, with the same tokens, and no color or pressed style of its own.
A select is set while its value differs from its default.
Muted text, counts and badges inside a set button take the label color, and a badge there has no tint of its own.

## Forms, rows and text sizes (#1360, helix-ui 22.9)

New and migrated UI builds on these helix primitives (migration: #1354); existing views move over in their own issues.

- Form field: `hx-field` (`HxField`) around one control (`hx-input`, `hx-checkbox`, `hx-radio`, `hx-switch`, `hx-select`), with the inputs `label`, `hint`, `error` and `required`.
  It wires `id`/`for` and the `aria-*` attributes, so do not build label, hint or error markup and CSS in a component.
- Selects (#1361): every select is an `hx-select size="small"` in an `hx-field`, with an `ariaLabel` (or `ariaLabelledby`) and, for a visible label, the same text as the field's `label`.
  `[options]` come from a `computed` (`ui/select/select-options.ts`), because a new array rebuilds the open list; bind `[value]` and `(valueChange)`.
  An action picker (the bulk bar of Issues) has a `placeholder` and resets itself with `#pick` and `pick.value.set(null)`.
  `styles.css` gives `.hx-select-sm` the `--control-height`; components have no `select` CSS.
  Inside a dialog the list opens in the dialog (`DialogShell` provides `usePopover: "inline"`, the page behind a modal dialog is inert) and the shell leaves the keys of an open list alone.
  `ui/select-usage.spec.ts` checks the `hx-select` rules.
  A native select fails `helix/no-raw-control` (the exception, the run picker of the bottom panel with its option groups, is in `scripts/lint/helix-allow.json`) and, in TypeScript, the `native-select` ratchet.
  Specs drive a select with `src/testing/select.ts` (`choose`, `optionLabels`, `shown`).
- Inputs (#1362): every text input and textarea is `hx-input size="small"` in an `hx-field`; a path picker with a button is an `hx-input-group` in that field.
  Checkboxes are `input[hx-checkbox]`, on/off settings `input[hx-switch]`; radios stay native.
  The hint and the error of one field are `[hint]` and `[error]` of its `hx-field` (it writes `aria-describedby` and `aria-invalid`; a spec finds the shown error as `.hx-field-error-shown`).
  Any other error the user has to act on is `<hx-message severity="error" size="small">` (it is the alert itself), `closable` for a floating one that can be dismissed.
  `styles.css` sets the height, text size and width of the inputs with zero specificity (`:where`), so a component may shape a search field; it hides the field labels of a pane grid row on a wide window, where the header names the columns.
  `ui/input-usage.spec.ts` checks this.
- Rows (sidebars, search results, outlines, pickers): `<hx-list aria-label="…">` (`HxList`, `role="list"` or `"listbox"`) with `button[hx-list-row]` or `a[hx-list-row]` (`HxListRow`, inputs `selected`, `current`); `.hx-list-row-icon`, `.hx-list-row-label` (truncates) and `.hx-list-row-meta` inside.
  The list owns the keyboard (one tab stop, arrows, Home, End).
  The command and jump palette, the agent picker and the chip picker are built on it (#1363): in a palette the focus stays in the field, `[selected]` is the highlighted row (a `listbox`; headings are `role="presentation"` divs) and the jump palette swallows Tab, so the list's tab stop is never entered; density comes from the `--h-list-row-*` tokens on `.rows`.
  A disabled palette row is `aria-disabled` and stays hoverable (its `title` says why).
  `styles.css` gives selected rows the text color (`ui/list-row-contrast.spec.ts` checks every scheme).
  The sidebar's space cards stay hand-built (treeitems with nested buttons, drag and ArrowLeft/Right); the `hand-built-rows` ratchet holds that allowlist (reason in `scripts/ratchets/check-hand-built-rows-ratchet.mts`).
- Text sizes and spacing (#1365): every font size in a component style (a `.css` file, `styles`, a CodeMirror theme) and in `src/styles.css` is `var(--h-font-size-xs|sm|md|lg|xl|2xl|3xl)` (0.75 to 2rem) or `inherit`.
  Spacing (`gap`, `padding`, `margin`) is `var(--h-space-1)` to `var(--h-space-8)` (0.25rem steps; 7 is 1.75rem, 8 is 2rem), and `calc(var(--h-space-1) * n)` for a value between or beyond the steps.
  Shadows and backdrops are `--h-overlay-popover-shadow`, `--h-overlay-modal-shadow` and `--h-mask-background`; no hex, `rgb()` or `hsl()`.
- No control look in a component (#1365, rule in the [style guide](../STYLEGUIDE.md)): `ui/component-styles.spec.ts` checks sizes, selectors and colors.
- Status bar tones: `src/styles.css` sets `--h-warn-color` and `--h-error-color`, because the fallbacks of helix-app are muted colors.

## Toasts (#1040)

- One `app-toasts` (`ui/toasts/`, mounted in `app.html`) holds the single `<hx-toast position="bottom-right">`; `app.config.ts` provides `HxMessageService`, and `core/toast.ts` (`MESSAGES`, `injectMessages`, `TOAST_MS`, `TOAST_ERROR_MS`) is how services reach it (a spec without the provider gets its own instance; `src/testing/toasts.ts` has `lastToast` and `testMessages` to read it).
- The stack sits in a `popover="manual"` layer, so it is in the top layer like a modal `<dialog>` and readable above one; every change of the message list shows the popover again, which moves it in front of a dialog opened since.
- `SpaceActions.notify(message, severity)` and `fail(message)` (error, stays 10 s instead of 5 s) are the one entry for results.
  They no longer touch the status bar `warning`, which is left for layout warnings and "Opened the existing space".
  The restored-tab notice of the editor area is a toast too.
- A failed settings write (`SettingsStore.write`, the theme, color scheme and sidebar writers, a rejected value, a settings import or export) sets the inline `writeError` and shows an error toast with the reason; nothing is only logged.
  Export and import results are success toasts.
- When a toast, an inline state or a notification: [style guide](../STYLEGUIDE.md) (lasting states may also be in the status bar; the notification center is `core/notification-center.ts`).
  "Fetch all" no longer shows progress lines (a toast per step would pile up), only the summary.

## Loading states (#1041)

- `ui/loading/delayed.ts`: `delayed(source, ms)` (a signal that turns true after `source` was true for `ms`, false at once), `delayedSkeleton` (`SKELETON_DELAY_MS` 200) and `delayedBusy` (`BUSY_DELAY_MS` 1000).
  Views never time a placeholder by hand.
  `app-loading-rows` (`ui/loading/`) renders `hx-skeleton` rows after 200 ms and announces the state (`role="status"`); it replaces the "Loading…" text of Changes, the GitHub inbox, pull requests, issues, milestones and the detail panes, the task picker, Runs and the Explorer.
- A control that starts an action is disabled at once; its changed label ("Creating…", "Refreshing…") shows after 1 s (`delayedBusy`: space dialog, GitHub and Runs refresh).
- `TaskStarter.steps` (`core/task-steps.ts`, shown by `app-task-progress` in the status bar component) lists create worktree, run setup and start agent with the current one marked while a task creates a space with a worktree.
  Setup and the agent start run in one `create_space` call, so they are marked together.
- `prefers-reduced-motion: reduce` (`styles.css`): the working dot is a static ring instead of the pulse and `transition-property` leaves out `transform` (`ui/reduced-motion.spec.ts`).
- New pane (#1049): "New pane" (sidebar menu, palette `newTerminal`, `CmdOrCtrl+T`) opens the `new` dialog of `app-pane-dialog`: a radio choice of Terminal (default) and one entry per installed harness of `get_harnesses` (`available`), no directory (`terminal_create` with `cwd: null`: the server uses the space directory).
  `PaneActions.confirmNew(agent?)` creates the pane and then calls `agent_start`; a failed start keeps the shell pane and sets `error`.

Silent tab (#1149): the editor tab shows no text for a silent agent.
Its spinner gets `.silent` (rule `app-tab-head .spinner.silent` in `styles.css`: dashed arc that stands still) and the tab tooltip ends with `· silent 12m` (`withSilent`, the one-minute clock).
`TabItem.mark` is gone; the space card keeps its `silent 12m` text.

Tab header (#1505): `app-tab-head` (`src/app/tab-head/`) draws the state, kind icon and lock of a terminal tab.
While the pane is `working`, `app-icon` `loader` replaces the dot (silent panes too, as on the space card), in the room of the 8px dot; both carry `Status: <state>` (plus `, silent`) as `role="img"` label.

Done with a warning (#1152): `agent_tone: "warning"` (only with `done`; `plainTerminal` and `applyStatus` drop it otherwise).
The dot is a diamond in `--status-warning` (`.status-done.warning`, not color alone) in the sidebar rows, the space card (with `done: warning`), records, the overview and the tab; the tab tooltip ends with `· done with a warning: <msg>` (`tabMarks`).
`paneNeedsAttention`, `waitingCount`, `nextWaiting`, the jump palette and `Attention.observe(…, warnings)` count it like `blocked`/`error`.

New pane dialog (#1185): each type is a `label.type` row (icon, name, muted second line: Terminal "Shell in the space's directory", an agent its `command` plus `statusNote`) around a visually hidden radio, so arrow keys, Tab and screen readers stay native; the selected row (`:has(input:checked)`), hover and `:focus-visible` (on the row) use tokens only; a double click on the row (the label, not the hidden radio) submits the form.
In `styles.css`, `dialog.dialog label:has(> input[type="radio"])` has the row layout of checkbox labels for every dialog.

- Tab width (2026-11-23): `--tab-width` is only the maximum a tab may take (`max-width`); a tab is as wide as its content (`width: auto`), so a short title leaves no empty space after the close button.

## Ended terminal history (#1233)

An ended terminal (host gone, #1195) arrives as a snapshot and a `closed` record with `code: "exited"`; `TerminalView` sets `ended`, keeps the xterm grid and its scrollback, and takes the focus so Ctrl+Shift+C / the Edit menu `copy` event reach it.
Only then does a right click open the one-entry Copy menu (`copy-menu.ts`, disabled without a selection).
A running terminal keeps the webview's own menu.
Spec: `terminal-view-ended.spec.ts` (a separate file because `terminal-view.spec.ts` is at its line baseline).

## Context menus (#851)

- Rules: [style guide](../STYLEGUIDE.md).
  `app-context-menu` (`src/app/ui/context-menu/`).
  The component owns the backdrop, the focus (taken on open, returned to the opener), Arrow/Home/End/first-letter/Enter/Escape, group separators and headings, the clamping inside the window (`clampMenu`, `alignRight`) and disabled entries (`disabled: "reason"` is the tooltip, dimmed, focusable, picks nothing).

## Dialogs (#848)

- Rules: [style guide](../STYLEGUIDE.md).
  Components use decorator inputs in the shell and `Icon` because the specs run without Angular's compiler transform.
- Focus and keys of `app-dialog-shell` (`src/app/ui/dialog-shell/`): the shell moves the focus into the dialog (first field, else the confirming button; `[cancelDefault]="true"` for a destructive or risky confirmation puts it on Cancel and Enter does not confirm), keeps Tab inside, emits `cancelled` for Escape, backdrop and the close icon, `confirmed` for Enter outside a form, a button and a list, and returns the focus to the opener.
- Project panel (#1424, #1562, [ADR 0023](../adr/0023-space-panel-on-the-right-beside-the-pane-editor.md); called Project in all user-visible text, code ids keep `space-panel`/`toggleSpacePanel`): the rail (`projectRail` in `space-panel/project-rail.ts`; an `hx-activity-bar` placed straight in the slot so the shell child rules frame it, not wrapped in a component, with `side="right"` `size="small"` in the `activity-end` slot of `hx-app-shell`, outside the `@if`) is always visible; its items are one per visible view (Files, Changes, Checks, #1632; icon `SpacePanelSection.icon`, icon templates `ng-template[appRailIcon]` in `app.html`, items built by `projectRail.items` from `PanelViews.views()`); a click shows that view and opens the panel, a click on the shown view's item collapses it, only the shown view's item is marked while the panel is open.
  The toolbar has no button.
  `app-space-panel` (`src/app/space-panel/`) in the `panel` slot of `hx-app-shell`, rendered only while `ui.spacePanel.open()` (rail item, `toggleSpacePanel`: CmdOrCtrl+L, palette).
  Open state and width are UI state (`core/space-panel-state.ts`); the shown view (`view`, absent in old state = Files) is stored too; the panel shows exactly one view, filling its height.
  `PanelViews` (`panel-views.ts`) holds the visible views, the shown one (falls back to Files while the chosen one is hidden) and `toggle(id)`; the palette commands "Toggle Project Files/Changes/Checks" (`toggleProjectFiles` etc., no default shortcut, offered only for a visible view) and Mod+L (last shown view) go through it.
  `ActiveSpace` (`active-space.ts`, injected by `PanelViews`, which `App` injects, so it follows tabs while the panel is hidden) is the space of the focused group's active tab; sections inject it.
  A view is one entry of `SECTIONS` in `sections.ts` (id, title, component, icon, optional `visible` over the space node and its pull request, which hides it and its rail item); the panel renders the shown one only for a local space with a directory.
  Width: at least 220px, a drag or arrow key leaves the editor area (`.hx-app-shell-main`) 320px, and `src/styles.css` shrinks the panel in a narrower window without changing the stored width.
- Space panel sections (#1427): `changes-section.ts` (shown inside a git repository) reads `changes_list` scope `base` plus `repo_root` (listed paths are relative to the top level) on a new directory or git state (`SpaceNode.repo`), a `done` agent inside the directory (`agentDoneWithin` of `changes/changes.ts`) and window focus; a click is `EditorTabs.openChanges(dir, file)` (a Changes tab in another scope goes back to `base` for a file it lacks), the menu has Preview and Open in external editor, disabled for a deleted file.
  `checks-section.ts` (shown when `SpacesStore.pulls()` has the directory, so never on `main` or `release/*`) reads `github_pull_detail` again when head commit, state or check counts of that pull request change (`PrWatch` refreshes them while checks are pending); a failing check with a web URL has "Log", which opens it in the browser.
- Pane editor (#1402, ADR 0023 and 0024): the tab `editor:<paneId>` (`paneEditorTab`, kind `editor`; `tabPaneId` answers its pane, so it prunes and closes with the pane, `EditorTabs.closePane`).
  Every entry ("Open editor" in the tab, sidebar and split-leaf menus, palette and `openPaneEditor`) goes through `PaneEditorOpener` (`core/pane-editor.ts`; a pane on a machine is refused with `PANE_EDITOR_REMOTE_REASON`) to `EditorTabs.openPaneEditor`: one per pane, opening again activates it; placement `paneEditor.placement` (`rightGroup` of `editor-layout.ts`).
  `app-pane-editor` (`src/app/pane-editor/`, loaded with `@defer`) exists only while its tab is active; root, expanded folders, file tabs, tree width and scroll per file live in `PaneEditorStates` until the tab closes.
  They are also kept in the UI state (`paneEditors`, `core/pane-editor-layouts.ts`, #1407) and restored once the root is known: a file that no longer exists is dropped, no contents or dirty buffers are stored, the entries of closed panes are pruned on each snapshot (`spaces-store.ts`), and closing the tab forgets the entry.
  The root comes from `fs_pane_root` and is asked again when the pane's `foreground_cwd` or `cwd` change; another answer shows the "The pane now works in X" bar, only "Switch" changes the tree.
  The active file (`file-view.ts`) is followed through `fs_watch` of its folder, because `preview_watch` has one user per path (the preview tab).
  "Switch" closes the file tabs, after asking about unsaved ones.
  The tree is `app-file-tree` (next entry).
  Specs: `pane-editor.spec.ts`, `pane-editor-restore.spec.ts`, `ui-state-pane-editors.spec.ts`, `editor-tabs.spec.ts`, `e2e/pane-editor.spec.ts`.
- Pane editor files (#1406): file tabs in the generic `tab-bar` (`PaneEditorState.files`; one preview tab per editor, replaced by the next preview unless dirty; double click or an edit pins).
  Open and close them only through `UnsavedChanges.openFile`/`closeFiles`: a buffer is dropped with its last view (preview tab or file tab) and only closing the last view of a dirty file asks Save, Discard or Cancel.
  Pane close, restart and space close ask before they end the pane (`PaneCloseGuard` of `core/quit-guard.ts`, `EditorTabs.releasePaneEditors`).
  A pane ended elsewhere leaves the editor tab open.
  The preview tab and the file view share `DocumentSession` and `app-conflict-bar` (`file-preview/`); Ctrl/Cmd+S in the pane editor saves the active file.
  The file tabs show the status letter of `changes_list` (`PaneEditor.git`, one `GitStatus` shared with the tree), which "Show in Changes" depends on too; it is read again when the pane turns done and on any `fs-changed` of the root, besides the tree's own reads.
  While the pane's agent is `working` a bar says so; nothing is locked (owner decision 2026-11-27).
- One writer view per file (#1405): `EditorDocument.writer` is the tab id of the one view that may edit (`claim`/`release`; "Edit" claims).
  Every other view (`DocumentSession.elsewhere`) is read-only, has no Edit, Save or conflict bar, and shows `app-writer-bar` ("Edited in <pane> editor" or "Edited in the preview tab", "Take over").
  `UnsavedChanges` releases the writer when its view closes the file; leaving the view for another tab keeps it.
  A clean buffer reloads in place (`SourceView.replacement` keeps cursor and scroll), a dirty one gets the conflict bar in the writer view.
- File menu (#1426): the context menu belongs to `app-file-tree`, so both trees have it.
  `app-file-tree-actions` (rendered while the menu or the delete question is open, so the tree alone needs none of its services) holds the entries (`fileMenu`) and the open actions; `tree-editing.ts` takes the name of New File, New Folder and Rename in a row.
  "Open in pane editor" shows only where the host sets `paneSpace` (the panel): `open-in-pane-editor.ts` takes the active tab's pane first, then any pane of that space whose root holds the file.
  The tree updates from the watch, never by itself.
  Writes: `file_ops.rs` in `changes-and-git.md`.
- File tree (#1425): `app-file-tree` (`src/app/file-tree/`) is the one tree of ADR 0023, of the Files section and the pane editor; it knows nothing of either.
  Inputs `root` (a space directory or pane root, else the backend refuses), `view` and `gitState`; output `opened` (`path` relative to the root, `pinned`); it opens nothing itself.
  `dir-listings.ts` watches a directory (`fs_watch`), then reads it (`watchDir`, `fs_list`, dot files included), for the root and each expanded folder that can be seen; collapsing unwatches.
  `git-status.ts` reads `changes_list` scope `base` (the Changes tab's source) and `repo_prefix` on a new root or `gitState`, an `fs-changed`, a `done` agent inside the root and window focus; folders show the letter of the strongest change below them (conflicted over modified over added over untracked), and a deleted file marks its folders.
  A host that shows the marks too passes its `GitStatus` as `status`.
  Expanded folders, selection, filter and "Ignored" are a `TreeView` the host owns: the panel keeps one per space and root in `FileTreeStates` while the app runs (ignored files hidden at first), a pane editor one in its `PaneEditorState` (ignored files shown at first; "Switch" starts a new one).
  `hx-tree` renders every row, so a directory shows `PAGE` (200) entries plus "Show more" and rows use `content-visibility: auto`.
  The filter narrows loaded names only.
  Click or Enter previews, double click or Ctrl/Cmd+Enter pins.
- `files-section.ts` opens through `EditorTabs.openPreview(path, pinned)`: unpinned replaces the group's preview tab (the close guard drops its clean buffer), and a tab with unsaved changes is pinned and never replaced.
- Quick open (#1403): `app-quick-open` (`pane-editor/quick-open.ts`) lists `fs_search` of the editor's root (backend order, ignored files already skipped; one search at a time, then the latest query; Enter is ignored until the rows answer the typed query) and marks the matched characters (`pathPositions`: the file name first, as the backend ranks).
  `quickOpen` (`CmdOrCtrl+P`) is a view action (`VIEW_ACTIONS` in `core/shortcuts.ts`): `matchShortcut` skips it, so the window never runs it and it has no menu item or palette entry; the host of `app-pane-editor` (focusable) matches it with `Keymap.is`, also for Cmd on macOS.
  Enter shows the file in the editor, Escape closes the list only.
  Spec: `quick-open.spec.ts`.
- Pinned scripts in the toolbar (#1317): `app-toolbar` injects `PinnedScripts` (`core/pinned-scripts.ts`; `buttons`: `PinnedButton[]` of name, description, `reason`; `run(name)`), which keeps `ScriptEntries` read for the focused space (an effect calls `reload`) and runs through `ScriptEntries`/`ScriptRuns.startFocused`, the palette's run (#1094).
  One outlined secondary small button per pinned script that exists and counts (valid, not hidden), in the pinned order; the tooltip is the disabled reason (`runBlock`, e.g. "needs an open file"), else the description.
  Up to `INLINE_SCRIPTS` (4) buttons show; the rest collapse into a "+N" button with an `app-context-menu` (a disabled entry gives its reason).
  A fixed count, not a measurement, so it is the same on every width.
  The Scripts tab has "Pin to toolbar"/"Unpin" per valid row and lists a pinned name with no valid script once as "pinned, missing" with Unpin.
  The repository root is the project script directory without `/.agents/scripts` (`scriptRoot`); pure helpers in `core/pinned-scripts-model.ts`.
  A remote space's pins are under `<machine>::<root>` (`pinKey`, #1097).
  Specs: `toolbar.spec.ts`, `scripts-view.spec.ts`, `pinned-scripts-model.spec.ts`, `pinned-scripts.spec.ts` (the service with stubbed entries and runs).
- Agent board preview (#1371): a click or Enter on a card of `agent-board/` opens `AgentTerminalDialog` (`app-dialog-shell` with `app-terminal-view`, `wanted` = `observe`), never control by itself; "Take control" sets `wanted` to `control` (the view still falls back to its own "Take over" when another client holds it).
  Closing drops the stream, the terminal keeps running.
  "Open tab" closes the dialog and emits `paneChosen`.
  Opening calls `AgentSeen.acknowledge` (`terminal.mark_seen`).
  The spec replaces `TerminalView` with a stub.

## Ports (#1376)

`core/ports.ts` turns `listening_ports` (#1375) into tags: the space row of the sidebar (`space-card`) shows an `hx-tag` per port with an Open button that opens `http://localhost:<port>` in the system browser (`TauriBridge.openUrl`); the tab head shows no port tag (#1801); the tab tooltip lists the ports as text (`withPorts`, through `tabMarks`).
A remote tab names its machine once: the `remote` icon of the tab head (aria label and tooltip: the machine), no `<machine>: ` prefix on the tab label; `withMachine` stays in the tab tooltip, window title, jump palette and notifications.
A port of a machine says "on <machine>" and offers no link (forwarding is #958).
No ports, or no field, shows nothing.
The browser pane (#1352) is not shipped: switch `openPort` then.

- Resources of a terminal in the sidebar (#1611): the `memory` and `cpu` values of a terminal row are plain text (`.res-value`) like those of the space line, and the row's activity icon button (`app-terminal-resources`, `src/app/ui/terminal-resources/`, `SpaceCard.paneResources`, shown only when a value carries a `terminalId`, #1792) is the one control that opens an `hx-popover` with the process list (`terminal_processes`, read on every open) and the last memory and CPU peaks with time and largest processes (`terminal_resources`).
  Both Tauri commands (`src-tauri/src/terminal_resources.rs`) route by the qualified terminal id, so a remote terminal asks its machine's server.
  An `unknown_method` answer (older server) turns the value into plain text for good; a failed peak request keeps the list; an empty peak shows no section.
The space card's header has an `activity` button (#1692) that opens `app-space-resources`: one section per terminal in the order of the rows, with the space total on top.
The memory and CPU values of the space's details line are plain text (`.res-value`, #1763), so the header button is the one control of the overview; the values carry no `terminalId` and no tab stop.

The Advanced mode of the script editor is `app-script-source-editor` (#1756): CodeMirror with `yamlFrontmatter({ content: markdown() })`, the diff's highlight and theme, line numbers, history and `findExtension`.
It reports only the user's edits; an outside text is applied as a remote transaction and only when it differs (CRLF normalized), so the cursor stays.
Tab indents, Escape blurs the editor (or closes the search panel first).

## Chat tab (#1845)

`chat-tab/` (`app-chat-tab`) is the conversation of one pane as an editor tab: tab menu "Open as chat" (`runTabMenu` in `tab-menu.ts`, offered while `supportsFlow`), tab ids in `core/chat-tab-id.ts`, closed with its pane like the flow tab.
It has its own `Subagents` and follows with `{ mainEntries: true }`; it takes no controller and sends nothing but what `app-prompt-bar` sends.
`core/chat-items.ts` (`chatItems`) makes every user text a prompt; `transcriptItems` of the Output panel is another function.
Answers go through `renderMarkdown` (the `chatMarkdown` pipe, pure, so old answers are not rendered again); a link opens only for `http(s)`, through `TauriBridge.openUrl`.
While `Subagents.pending` it shows `app-loading-rows`; a rejected watch (`Subagents.failed`) is an `hx-message` with Retry, since `Subagents` retries only a transcript that is not there yet.
A server without `main_entries` is told by `Subagents.mainEntriesMissing` (the agent has answered, no messages came), shown for remote panes only after `OUTDATED_AFTER_MS`.
"Show terminal" of a blocked agent opens the pane and focuses its xterm by the `data-terminal` attribute of `app-terminal-view` (`chat-tab/focus-terminal.ts`).
