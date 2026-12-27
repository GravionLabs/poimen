# Files and editor

poimen shows the files of a space next to its terminals: a panel on the right for the active space, an editor beside a pane, and preview tabs for single files. All of this reads local files; a space or pane on a [remote machine](/guide/remote-machines) is not read.

## The Project panel

The rail at the right window edge has one icon per view (Files, Changes, Checks). A click shows that view in the *Project* panel on the right and opens it; a click on the icon of the shown view collapses the panel. The panel shows one view at a time, filling its height. `CmdOrCtrl+L` or the command palette (*Toggle Project Panel*) opens it with the last shown view; *Toggle Project Files*, *Toggle Project Changes* and *Toggle Project Checks* act like the icons (bind a shortcut in the settings). It follows the space of the active tab, and you can drag it wider or narrower.

- **Files.** The file tree of the space's directory, with the git status of each file against the base branch. A folder shows the strongest change below it. The filter field narrows the names already loaded, and *Ignored* shows or hides ignored files.
- **Changes.** Inside a git repository: the changed files with their added and removed lines. A click opens the diff in the [Changes tab](/guide/changes).
- **Checks.** When the branch has a pull request: its check runs. A failing check has *Log*, which opens it in the browser. The switch [**Watch pull request**](/guide/github#watching-a-pull-request) lets failed checks, a conflict and new review comments prompt the agent of the space.

<Screenshot src="space-panel-dark.png" light="space-panel-light.png" alt="The Project panel on the right of the window with its views Files, Changes and Checks (one shown at a time): the file tree with git status letters, three changed files with line counts and a pull request with two passing checks and one failing check" caption="The Project panel: files, changes and checks of the active space (demo data)." />

A click on a file opens a preview tab, a double click pins it. The context menu of a file or folder offers *New File*, *New Folder*, *Rename* and *Delete* (to the trash of your system, after a confirmation), copies the path and opens it elsewhere. poimen writes only inside the directories of open spaces.

## The pane editor

*Open editor* in the menu of a pane or its tab, or `CmdOrCtrl+Shift+E`, opens the files of that pane in a tab of their own, by default beside the pane (`paneEditor.placement`). The root is the git repository the pane works in, else its directory. When the pane moves somewhere else, a bar offers *Switch*.

<Screenshot src="pane-editor-dark.png" light="pane-editor-light.png" alt="A Claude Code pane with its editor beside it: a file tree with git status letters and the open file backend.ts with syntax highlighting, under a note that the agent is working in this worktree" caption="The pane editor beside the agent's pane: file tree and file tabs (demo data)." />

- **File tabs.** A click in the tree previews a file, a double click or an edit pins it. The tabs show the git status of their file.
- **Quick open.** While the editor has the focus, `CmdOrCtrl+P` finds a file of the root by name; ignored files are skipped.
- **Editing.** A file is read-only until you press *Edit*. `CmdOrCtrl+S` saves. Closing the last view of a file with unsaved changes asks to save or discard them.
- **One writer.** Only one view of a file can edit it. The others are read-only and offer *Take over*.
- **Changed on disk.** If the file changes while you have unsaved text, for example because the agent wrote it, you choose *Reload*, *Keep mine* or *Compare*. Nothing is written before that.
- **While the agent works** a bar says so. Nothing is locked.
- **Find, replace, go to line.** `CmdOrCtrl+F` finds in the file, `CmdOrCtrl+Alt+F` replaces (in a file you are editing) and `CmdOrCtrl+G` goes to a line.

## Copy a line or its link

Right-click a line number, in the pane editor, in a preview tab or on the new side of a diff:

| Entry | Copies |
|---|---|
| **Copy path:line** | The full path and the line, such as `/home/me/app/src/a.ts:12`, or `:12-18` for a selected range |
| **Copy relative path:line** | The same with the path relative to the git repository |
| **Copy remote URL** | The GitHub link to these lines at the pushed commit |

**Copy remote URL** is disabled, with the reason, when the branch has no upstream, the remote is not GitHub, the file is not in a pushed commit or the lines differ from it. The last two entries need a git repository.

The open files, expanded folders, tree width and scroll positions come back after a restart. File contents and unsaved text are not stored.

In a terminal, Cmd+click (macOS) or Ctrl+click on a file path offers to open it; with `fileLinks.open` set to `pane-editor` it opens in the pane editor at that line.

## File preview

A preview tab shows one file and follows it on disk. Text files can be edited there as in the pane editor.

| File | Shown as |
|---|---|
| Markdown | rendered, with Mermaid diagrams, or as source |
| CSV and TSV | a table, or the source (very large files only as source) |
| PNG, JPEG, GIF, WebP and SVG | the image, fitted or at 100 % (up to 20 MiB) |
| Other text | source with syntax highlighting (up to 1 MiB) |

Rendered Markdown does not load images from the web: in place of one you see its alt text and its address as a link that opens in your browser. The address can carry data, so nothing is requested until you click. The same applies to the [chat view](/guide/agent-board#the-chat-tab) and to issue and pull request texts.

Binary files and files over these limits are not shown; *Open in editor* opens them in your external editor.
