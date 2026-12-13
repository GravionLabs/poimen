# File backend

Read before you touch listing, search, watching, creating, renaming or deleting files of a pane or space root.

## Reading

- A root has to be, with symlinks resolved, the directory of a local space or the root of one of its panes.
  Every reading call checks it, and a path that leaves the root, also through a symlink, is refused.
- The ignore flag follows `.gitignore`, `info/exclude` and the global file, not `.ignore`, and covers everything below an ignored directory.
- `.git` is never listed.
- A pane root is returned without the Windows `\\?\` prefix.
- Search is bounded in entries walked and results, and skips ignored files and symlinks.
- Each answered `fs_watch` needs one `fs_unwatch`, because the watch counts its users.
- The watch drops access events, because listing a directory raises them on Linux.

## Changing

- A change also has to lie inside the directory of an open space, so a pane root outside every space is read-only.
- `.git` is never changed, a symlink that leads out is refused and nothing replaces an existing entry.
- Delete goes to the system trash; macOS uses `NSFileManager`, so no Finder script runs.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0023](../../adr/0023-space-panel-on-the-right-beside-the-pane-editor.md): space panel and file trees.
- [ADR 0024](../../adr/0024-edit-files-in-poimen-with-codemirror-6.md): writes only inside space directories.
