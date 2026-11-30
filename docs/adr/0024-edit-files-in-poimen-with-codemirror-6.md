# ADR 0024: Edit files in poimen with CodeMirror 6

- Status: Accepted (owner decision 2026-11-30)
- Date: 2026-11-30
- Issues: #1336, Feature #1335, Feature #1400
- Builds on: [ADR 0001](0001-frontend-stack.md), [ADR 0023](0023-space-panel-on-the-right-beside-the-pane-editor.md)

## Context

Feature [#952](https://github.com/GravionLabs/poimen/issues/952) states that "poimen deliberately has no editor" and puts "Editing files in poimen" and Monaco out of scope. The file preview and the Changes diff are read-only; a typo or a review nit after an agent run needs the external editor. On 2026-11-26 the owner decided that editing is allowed. This ADR supersedes the editing exclusion of #952. The rest of #952 stays: the external editor, file links and the preview.

Two features build on editing: [#1335](https://github.com/GravionLabs/poimen/issues/1335) (edit in the preview tab and on the new side of the diff) and [#1400](https://github.com/GravionLabs/poimen/issues/1400), the pane editor: an editor tab per pane with the files of that pane's worktree (owner decision 2026-11-27). Agents write the same files while the user edits them, and several views can show the same file.

CodeMirror 6 is already in the app: the diff editor (`src/app/changes/`) and the preview's source view (`src/app/file-preview/source-view.ts`) use it, themed from the `--term-*` color tokens and loaded lazily.

## Decision

### Editor: CodeMirror 6, not Monaco

poimen edits files with CodeMirror 6. The evidence on Monaco comes from [stablyai/orca](https://github.com/stablyai/orca) at commit `4ffd36557ba` (2026-11-26), which edits with Monaco 0.55 through `@monaco-editor/react`.

| Point | Monaco in Orca | CodeMirror 6 in poimen |
| --- | --- | --- |
| Packaging | `monaco-editor` 0.55 and `@monaco-editor/react`; the chunk warning limit of the renderer build is 5 MB | Already a dependency, loaded through `@defer` blocks; a language loads when a file of it is opened |
| Workers | Own workers for the editor, JSON, CSS, HTML and TypeScript | None |
| TypeScript | The TS worker takes about 40 MB; Monaco has no idle stop, so Orca stops it after 60 s without a TS or JS model | No language worker |
| Defects worked around | A pnpm patch for a memory leak in the diff editor gutter; guards that catch errors of diff editor disposal and unhandled cancellation errors of `Delayer`; eager tokenization of the visible lines of diff panes, up to line 1000 | The app's CodeMirror code needs no patch or guard |
| Language intelligence | TS diagnostics are off and there is no language server, so the VS Code intelligence is not used | The same: highlighting, no diagnostics |
| Theme | Monaco's own theme system, separate from the app's tokens | Style rules over the CSS tokens; color schemes and light or dark need no second theme |
| WebViews | Orca runs on Electron (Chromium). Monaco in WKWebView and WebKitGTK, the WebViews poimen uses on macOS and Linux, is untested | Runs in these WebViews today, read-only; editing there is checked with #1337 |
| Theme and model scope (per pane) | The theme and the model registry are global: every instance has the same theme, and models are shared by URI and disposed by hand | Each view has its own state and extensions; poimen owns the shared buffer in one service |
| Several instances (per pane) | One shared copy of the library and workers; each editor and diff editor is a heavy object, and a missed disposal keeps it alive (the gutter leak) | One light view per editor, destroyed with its component |

Sharing one text between several views is Monaco's advantage: its models do it. With CodeMirror poimen writes that part itself. The single writer view below keeps it small.

### Save model: explicit save

- The user saves with an explicit action (Save, `Ctrl/Cmd+S`). A dirty mark shows on the tab. There is no autosave: it would race the agent that writes the same files.
- Closing a dirty view or the app asks Save, Discard or Cancel.
- A save carries the hash of the version the buffer is based on. The backend writes only when the file still has that hash and answers `conflict` otherwise.
- The write is atomic (temporary file and rename in the same directory) and keeps the line endings and the final newline. The app's own write is not reported as a change on disk.

### The file changes on disk

An agent, or anything else, may write the file at any time. Nothing is overwritten without a choice of the user.

- **Clean buffer**: it takes the new disk text in place; cursor and scroll position stay.
- **Dirty buffer**, found by the watch or by a `conflict` answer of a save: the buffer stays, and a bar offers:
  - **Reload**: the buffer takes the disk text.
  - **Keep mine**: the buffer stays dirty and takes the new disk version as its base. The next save replaces that version. A further change on disk asks again.
  - **Compare**: the disk version against the buffer in the merge view. It writes nothing; the choice stays open.

A deleted file counts as a change on disk: the buffer stays, and nothing creates the file again without a choice.

### Undo across reloads

A reload, automatic or chosen, is an edit of the buffer and part of its undo history. Undo brings back the text from before the reload; the buffer is then dirty against the new disk version, and only a save writes it. Undo history also survives a save. It lives as long as the buffer: closing the last view of a file or restarting the app drops it. No file contents and no unsaved buffers are stored.

### Where the backend writes

The backend writes only inside the directory of an open space. It checks every write after resolving symlinks, refuses a path or a symlink that leads outside, and refuses binary and too large files. The frontend's checks do not count. A pane editor whose root lies outside every open space's directory shows those files read-only.

### The pane editor and shared buffers

- The pane editor is an editor tab per pane, beside it. It is app UI state only: no server split leaf, no protocol change, nothing in `poimen-server`.
- One buffer per path, shared by all views: preview tab, diff and every pane editor. One service, `EditorDocuments`, owns the text, the base hash, the dirty state, the undo history and the conflicts.
- One writer view per file. The other views of that file are read-only, follow the buffer, say where it is edited and offer **Take over**. The buffer and its history stay.
- No lock while the pane's agent works. A bar says that the agent works in this worktree; the hash check and the choices above protect both sides.

### Out of scope

- Language servers, completion and diagnostics.
- Files of remote machines, for now.

## Consequences

- No new editor library, worker or patch. Editing adds code to the CodeMirror parts that are already lazy.
- Small fixes happen in poimen. Larger work still belongs in the external editor, which stays.
- poimen keeps the views of a shared buffer in step itself; Monaco's model registry would have done that.
- Unsaved changes are lost when the app dies; a normal close asks first.
- The hash check and the rename are two steps. A write that lands between them is replaced; the window is short and accepted.
- A file the user can read in a pane editor may be read-only there until its worktree is the directory of an open space.
- If poimen later wants language intelligence, this decision has to be looked at again.
- This ADR changes no code. [#1337](https://github.com/GravionLabs/poimen/issues/1337), [#1338](https://github.com/GravionLabs/poimen/issues/1338), [#1339](https://github.com/GravionLabs/poimen/issues/1339) and the PBIs of #1400 implement it.

## Alternatives

- **Monaco.** The editor of VS Code, with shared models, find and multi-cursor built in. But it adds workers, bundle size and a second theme system beside CodeMirror, needs the workarounds above, brings no language intelligence without a language server, and is untested in two of poimen's WebViews. Rejected.
- **Autosave, as Orca does.** No dirty state to manage. But a save would run while the agent writes the same files, and the user could not decide when their text replaces the agent's. Rejected.
- **Lock files while the agent works.** No conflicts between the two. But poimen cannot stop an agent's writes, and the user could not fix a file during a long run. Rejected.
- **No editing (keep #952).** Nothing to build. Every small fix keeps needing the external editor. Rejected by the owner on 2026-11-26.
