# File tree

Read before you touch the file tree, its menu, its git marks or how a file opens from it.
The backend rules for files: [`changes-and-git/files.md`](../changes-and-git/files.md).

## Decisions

- [ADR 0023](../../adr/0023-space-panel-on-the-right-beside-the-pane-editor.md): one file tree for the panel and the pane editor.

## Notes

- `app-file-tree` knows neither of its hosts and opens nothing itself.
- The context menu belongs to the tree, so both hosts have it; `app-file-tree-actions` exists only while the menu or delete question is open, so the tree alone needs none of its services.
- "Open in pane editor" shows only where the host sets `paneSpace`; it takes the active tab's pane first.
- The tree updates from the watch, never by itself, and only folders that can be seen are watched.
- The host owns expansion, selection, filter and "Ignored" (`TreeView`): the panel hides ignored files at first, the pane editor shows them.
- `hx-tree` renders every row, so a directory is paged and rows use `content-visibility: auto`.
  The filter narrows loaded names only.
- In the panel an unpinned open replaces the group's preview tab, and a tab with unsaved changes is pinned and never replaced.
