# Changes tab

Read before you touch the change list, the diff view, its modes or how a diff is read.

## List and diff

- The base of the diff (`changes_stack`) never fetches.
  Worktree creation and the deliver loop keep `git::base_ref` (`release/next` first) on purpose: the fewest-commits rule is only for a branch that already exists.
- The size limits for "Load diff" and for never offering a file are checked on the numstat counts and the file size before any content is read.
- The list is read on open, on refresh and when an agent inside the directory turns `done`; it never polls.
- The CodeMirror packages are pinned exactly and imported only by the diff and editor files, which load through `@defer`, so they stay out of the initial bundle.
  The image diff is deferred for the same reason.
- The editor theme comes from the `--term-*` tokens through CSS variables, so a scheme or light/dark change needs no rebuild.
- All files mode reads and mounts only the sections near the viewport; an unmounted section keeps its last height, else an estimate, so the scroll does not jump.
- Scrolling in that mode sets the selection without a read.
- Changes components use decorator `@Input`s, because the specs run without Angular's compiler transform (signal inputs and queries need it).

## Images

- SVG keeps the line diff, so comments and findings work on it.
- A symlink is not followed, and the text limits do not apply to images.
- The formats and size cap are those of the file preview.

## Task spaces

- A multi-repo task folder shows one independent Changes view per repository; `Space.repos` is server-owned and the app only reads it.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0023](../../adr/0023-space-panel-on-the-right-beside-the-pane-editor.md): space panel on the right (Files, Changes, Checks) beside the pane editor.
- [ADR 0029](../../adr/0029-multi-repo-task-spaces-and-repository-groups.md): multi-repo task spaces and repository groups.
