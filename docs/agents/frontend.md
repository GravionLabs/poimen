# Frontend shell

The Angular app (`src/`): shell, tabs, sidebar, boards and how the UI is wired and checked.
The UI rules (buttons, tooltips, menus, dialogs, feedback, forms) are in the [UI style guide](../STYLEGUIDE.md).
Notes follow the rules in `docs/agents-md-refs/notes.md`.
Read the topic file before you touch its topic.

Features import `core` (`src/app/core`), not the other way round: what `core` needs from a feature moves into `core`.
`ui/` and `themes/` are no features.
The `core-imports` and `import-circles` ratchets check this and circles of value imports.

- `frontend/shell.md`: before you touch the app shell, the split tab, the tab strip or the order of spaces and tabs.
- `frontend/terminal-view.md`: before you touch search, file links, copying by a program or an ended terminal.
- `frontend/setup-and-start-page.md`: before you touch the first-run setup or the empty start page.
- `frontend/status-bar.md`: before you touch the status bar or the paused-agent marks.
- `frontend/sidebar-cards.md`: before you touch the sidebar, its space cards or their menus.
- `frontend/tab-marks-and-icons.md`: before you touch attention marks, pane icons, the jump palette or tooltips.
- `frontend/templates-and-lint.md`: before you touch component templates or the lint and format setup.
- `frontend/fixtures.md`: before you change the markup or CSS of a component with fixtures, a screenshot script or the app tour video.
- `frontend/space-board.md`: before you touch the space board or the status of a space.
- `frontend/agent-board.md`: before you touch the agent board or the seen state of agents.
- `frontend/agent-scripts.md`: before you touch the Scripts tab, pinned scripts, the script editor or a script run.
- `frontend/ui-e2e.md`: before you add or change a test in `e2e/`, or the demo or fake backend.
- `frontend/buttons-and-toggles.md`: before you touch button colors, toggle buttons, filters or progress bars.
- `frontend/forms-and-rows.md`: before you touch form controls, list rows, text sizes or spacing.
- `frontend/feedback.md`: before you touch toasts, loading states or reduced motion.
- `frontend/dialogs-and-menus.md`: before you touch a dialog or a context menu.
- `frontend/pane-tabs-and-new-pane.md`: before you touch a terminal tab head or the "New pane" dialog.
- `frontend/space-panel.md`: before you touch the right-hand panel, its rail or its views.
- `frontend/pane-editor.md`: before you touch the pane editor, unsaved changes or quick open.
- `frontend/file-tree.md`: before you touch the file tree or how a file opens from it.
- `frontend/ports-and-resources.md`: before you touch port tags or the memory and CPU views.
- `frontend/chat-tab.md`: before you touch the chat view of a pane.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0001](../adr/0001-frontend-stack.md): frontend stack: Angular 22 and helix-ui, and when a component goes there.
- [ADR 0002](../adr/0002-color-schemes.md): color schemes: bundled and imported, a derived chrome, the `colorSchema` setting.
- [ADR 0007](../adr/0007-plugin-system-with-sandboxed-worker-and-view-contexts.md): plugins in a sandboxed worker and view contexts.
- [ADR 0010](../adr/0010-terminal-panel-for-shells-in-the-app.md): terminal panel for shells, agents in editor tabs, placement is a server-owned tab field.
- [ADR 0023](../adr/0023-space-panel-on-the-right-beside-the-pane-editor.md): space panel on the right (Files, Changes, Checks) beside the pane editor.
- [ADR 0024](../adr/0024-edit-files-in-poimen-with-codemirror-6.md): edit files with CodeMirror 6: explicit save, writes only inside space directories.
- [ADR 0032](../adr/0032-browser-pane-for-agents.md): browser pane for agents: CDP to an installed browser over a pipe.
