# Terminal view

Read before you touch search, file links, copying by a program or an ended terminal.

- File links resolve one buffer line at a time, so a path wrapped over two lines is not found.
  Only existing files are linked.
  A pane of a remote machine has no links.
- Terminal search: xterm searches only what it holds, the attach snapshot plus later output.
  The bar needs a `z-index` above xterm's layers, and its controls wrap in a narrow pane (`e2e/terminal-search.spec.ts` measures it).
  Each view has its own bar, and the shortcut goes to the last focused terminal, so the Settings view keeps its own find.
  On macOS the shortcut arrives through the Edit menu item, elsewhere through the window's key handler; a second match in the view's handler would open it twice.
- A program's copy (OSC 52) is written by the host, not by `navigator.clipboard`: WebKit wants a click or a key press for that.
  It counts what the view received as controller, not the current mode, because xterm parses later than the records arrive: a program that copies and exits would lose its text.
- A view takes the focus only for the tab or pane the user activated: a background attach or exit must not move it from the pane being typed in, which would also make that pane read-only.
- An ended terminal keeps its grid and scrollback and keeps a focus it had, so copy shortcuts reach it.
  Only then does a right click open the app's Copy menu; a running terminal keeps the webview's menu.
  Its spec is separate because `terminal-view.spec.ts` is at its line baseline.
