# Pane editor

Read before you touch the pane editor, its file tabs, unsaved changes, the writer of a file or quick open.

## Decisions

- [ADR 0023](../../adr/0023-space-panel-on-the-right-beside-the-pane-editor.md): the pane editor beside the panel.
- [ADR 0024](../../adr/0024-edit-files-in-poimen-with-codemirror-6.md): explicit save, writes only inside space directories.

## Notes

- One editor per pane, closed with its pane; every entry goes through `PaneEditorOpener`, which refuses a pane on a machine.
- `app-pane-editor` exists only while its tab is active, so state lives in `PaneEditorStates`.
  The UI state stores no contents or dirty buffers.
- A new pane directory only shows a bar; the tree changes on "Switch", which asks about unsaved files.
- The open file is watched through `fs_watch` of its folder, because `preview_watch` has one user per path (the preview tab).
- Open and close file tabs only through `UnsavedChanges.openFile` and `closeFiles`: a buffer is dropped with its last view, and only closing the last view of a dirty file asks.
- Pane close, restart and space close ask before they end the pane; a pane ended elsewhere leaves the editor tab open.
- While the pane's agent is `working` a bar says so and nothing is locked (owner decision).
- One view per file may write (`EditorDocument.writer`); the others are read-only and offer "Take over".
  Leaving the writer view for another tab keeps the claim.
- A clean buffer reloads in place and keeps cursor and scroll; a dirty one gets the conflict bar in the writer view.
- `quickOpen` is a view action, so the window never runs it and it has no menu or palette entry; the focused editor host matches it.
  Enter is ignored until the rows answer the typed query.
  Matches are marked in the file name first, as the backend ranks.
