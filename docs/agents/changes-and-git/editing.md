# Editing files

Read before you touch the file buffer, saving, unsaved changes and quitting, or editing in the diff.

## One buffer per file

- `EditorDocuments` is the one owner of a file's buffer by path; every view goes through it, reads included, so a stale read is dropped and one a save crossed is repeated.
- A dirty buffer whose file changed, vanished or stopped being text gets a conflict, and nothing is written while it is open.
- CodeMirror's state survives tab switches only while the compartments are module constants and the edit callback is `dispatchTransactions`, not an extension.

## Saving

- A write keeps the dominant line ending and the final newline and replaces the file through a temporary file and rename.
- It is refused outside the directory of a space of the local backend.
- It records the new hash, so the watch does not report the app's own save.

## Closing and quitting

- A window close or "Quit" is held back while a buffer is unsaved.
- A repeated close or Quit more than 5 s after an unanswered `close-requested` exits anyway, so a hung webview cannot trap the app.
- "Quit" is the app's own menu item: the predefined one cannot be held back.
- A frontend action that ends the app asks `core/quit-guard.ts` first.
- A forced quit of the system (macOS Dock menu, logout) does not ask.

## Editing the diff

- A deleted, binary or conflicted file is read-only, as is one read with "Load diff".
- The editor follows the shared buffer in place and never rebuilds on a text change, comment or finding.
- A view that shows a dirty file without owning it registers a hold, so closing the Changes tab asks and the buffer is kept.
- The diff claims the writer on its first edit and releases it once the buffer is clean, so another view can edit again.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0024](../../adr/0024-edit-files-in-poimen-with-codemirror-6.md): edit files with CodeMirror 6: explicit save, writes only inside space directories.
