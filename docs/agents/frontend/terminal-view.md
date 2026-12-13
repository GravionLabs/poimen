# Terminal view

Read before you touch search or file links in a terminal.

- File links resolve one buffer line at a time, so a path wrapped over two lines is not found.
  Only existing files are linked.
  A pane of a remote machine has no links.
- Terminal search: xterm searches only what it holds, the attach snapshot plus later output.
  The bar needs a `z-index` above xterm's layers, and its controls wrap in a narrow pane (`e2e/terminal-search.spec.ts` measures it).
  Each view has its own bar, and the shortcut goes to the last focused terminal, so the Settings view keeps its own find.
  On macOS the shortcut arrives through the Edit menu item, elsewhere through the view's key handler.
