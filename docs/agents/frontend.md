# Frontend shell

The Angular app (`src/`): shell, tabs, sidebar, boards and how the UI is wired and checked.
The UI rules (buttons, tooltips, menus, dialogs, feedback, forms) are in the [UI style guide](../STYLEGUIDE.md).
Notes follow the rule in `AGENTS.md`, Areas.
Read the topic file before you touch its topic; the other topics follow below the index.

- `frontend/shell.md`: before you touch the app shell, the split tab, the tab strip or the order of spaces and tabs.
- `frontend/terminal-view.md`: before you touch search or file links in a terminal.
- `frontend/setup-and-start-page.md`: before you touch the first-run setup or the empty start page.
- `frontend/status-bar.md`: before you touch the status bar or the paused-agent marks.
- `frontend/sidebar-cards.md`: before you touch the sidebar, its space cards or their menus.
- `frontend/tab-marks-and-icons.md`: before you touch attention marks, pane icons, the jump palette or tooltips.
- `frontend/templates-and-lint.md`: before you touch component templates or the lint and format setup.
- `frontend/fixtures.md`: before you change the markup or CSS of a component with fixtures, or a screenshot script.
- `frontend/space-board.md`: before you touch the space board or the status of a space.
- `frontend/agent-board.md`: before you touch the agent board or the seen state of agents.
- `frontend/agent-scripts.md`: before you touch the Scripts tab, the script editor or a script run.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0001](../adr/0001-frontend-stack.md): frontend stack: Angular 22 and helix-ui, and when a component goes there.
- [ADR 0002](../adr/0002-color-schemes.md): color schemes: bundled and imported, a derived chrome, the `colorSchema` setting.
- [ADR 0007](../adr/0007-plugin-system-with-sandboxed-worker-and-view-contexts.md): plugins in a sandboxed worker and view contexts.
- [ADR 0010](../adr/0010-terminal-panel-for-shells-in-the-app.md): terminal panel for shells, agents in editor tabs, placement is a server-owned tab field.
- [ADR 0023](../adr/0023-space-panel-on-the-right-beside-the-pane-editor.md): space panel on the right (Files, Changes, Checks) beside the pane editor.
- [ADR 0024](../adr/0024-edit-files-in-poimen-with-codemirror-6.md): edit files with CodeMirror 6: explicit save, writes only inside space directories.
- [ADR 0032](../adr/0032-browser-pane-for-agents.md): browser pane for agents: CDP to an installed browser over a pipe.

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
