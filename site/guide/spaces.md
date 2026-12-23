# Spaces and layouts

## Spaces and the sidebar

The sidebar lists **spaces**, one per project directory, with their terminals. Each card and row shows what you configure it to show: the agent and its status, the git branch (`wt` for a linked worktree), the directory, a pull request badge with its checks, and counts such as changed files or commits ahead and behind. A filter field matches name, agent, branch, tab and directory. The arrow keys, Home and End, and type-ahead move through the rows; Enter opens one.

- **Cards.** Each space is a collapsible card with its panes (the tab is secondary text); `sidebar.rows` defines what its lines show. A badge tells agents by kind (`cl` for Claude Code) from plain terminals (`>_`). The card header shows the status dot, name and state, the details line the branch, directory, changed files and pull request, and each pane row its status message, state or the tokens of a script. An old `sidebar.layout` or `sidebar.agents` entry in the config is ignored.
- **Workers.** An agent that another agent started shows one line: its name and status. Harness and model, branch, directory, who started it, and its run, dispatch and report are in the row's tooltip.
- **Git state.** Branch and worktree come from a read-only `git rev-parse` in the pane's directory; changed files and ahead/behind from one `git status` (limited to 2 seconds), refreshed when the window gets the focus, when an agent finishes and every 60 seconds while the window has the focus.
- **Repository color.** A card of a space in a git repository carries a color mark; a checkout and its worktrees share it. *Change color...* in the space menu picks another one.
- **Linked issue.** A space started from an issue shows it as a chip on its card.
- **Order.** Drag spaces and tabs to arrange them, or sort by name, attention or most recently used (`sidebar.sort`). Pin a space from its menu to keep it on top. Spaces in linked git worktrees sit below the space of their main checkout.
- **Explorer.** The second item of the activity bar browses directories. Double-click a folder or pick *Create space here* to open it as a space.
- **Notifications.** The bell lists the last 100 status changes (blocked, done) of all spaces, newest first, with time, tab and message. A click opens the tab and marks the entry read; *Mark all read* clears the marks. The list lives in memory for the session only.
- **Width.** Drag the sidebar's edge (or use the arrow keys on it) to resize it; `Cmd/Ctrl+B` hides it. Its width, the open tabs, the active tab, the editor groups and the split sizes are kept by the app, so poimen reopens as you left it; tabs whose terminal no longer exists are dropped with a notice. The window works from 720 pixels wide.

<Screenshot src="sidebar-dark.png" light="sidebar-light.png" alt="The Spaces sidebar as cards: each space is a card with its panes, the agent and its status, and remote machines sit below" caption="Space cards: one collapsible card per space with its panes, agent status and directory (demo data)." />

## Creating, splitting and closing

- **New space:** the **+** in the Spaces header, a folder in the Explorer, or the command palette. The dialog has a directory field that completes as you type, **Browse** for a folder picker, and a label (default: the directory name). A space that already has a pane inside the directory, else one labelled with the directory name, is focused instead and nothing is created. A label another space uses falls back to the path relative to your home. A missing directory or a failing server call shows the error in the dialog.
- **Close space:** *Close space* in the space's menu, the x left of the chevron on its row (shown on hover, on keyboard focus and for the active space; `Tab` reaches it and `Enter` or `Space` triggers it), or **Close Space** in the command palette for the space of the active tab. It ends every pane in the space, so a space with panes asks first, naming the number of panes and agents; an empty one closes at once. The neighboring space gets the focus. If the server refuses, the error shows and the space stays.
- **New pane:** `CmdOrCtrl+T` or right-click a space. A dialog asks for the type: Terminal (the default) or an installed agent; the pane starts in the space's directory.
- **Split:** right-click a pane or its tab, *Split right* or *Split down*. The new shell starts in the pane's directory.
- **Start agent:** right-click a shell pane, *Start agent...* (the agent kind, an optional name that defaults to the kind, and optional arguments split on spaces). The pane has to be at its shell prompt.
- **Rename and close:** from the same menu. To rename a terminal in place in the sidebar, double-click its name, press F2 on the focused row or pick *Rename*. Enter or leaving the field saves, Escape cancels, and an error shows next to the text, which is kept. Closing a pane always asks first and warns while an agent works or waits. It ends the terminal: the shell and every process of its session (background jobs, dev servers) get SIGHUP and, after 5 seconds, SIGKILL (on Windows the terminal's job object is ended); a process that left the session (`setsid`, a daemon) stays, as in any terminal. Closing a **tab** only closes the view. An empty name clears the terminal's name.

A space that lost its terminals, for example after a restart that could not adopt them, offers a **Rebuild** button that builds its layout again in its directory.

## Worktree folder

A worktree that poimen creates (a task, an agent, a branch or a pull request) lies in the repository, at `<main checkout>/.worktrees/<branch>`, with `/` in the branch written as `-`. Before the first one, poimen adds `/.worktrees/` to `.git/info/exclude` unless an ignore rule already covers it, so `git status` stays clean and nothing has to be committed. Worktrees you already have stay where they are and are reused.

`tasks.worktreeDir` in `config.json` or the project file names another folder; an absolute path or a `..` path puts it outside the repository. A value with a placeholder, such as `../{repo}-{nr}`, is the template of the whole worktree path.

Two things to watch with a folder inside the repository:

- A tool that scans from the repository root without ignore rules sees the copies.
- A worktree without its own `node_modules` resolves the one of the main checkout.

## Editor tabs and live terminals

A pane opens as a tab above the terminal: a click opens a preview tab, a double click pins it. Tabs reorder by drag, and a tab can be split right or down into another group (`CmdOrCtrl+\`). Only the active tab of each group streams; the others keep running on the server.

A pane opens **for input** when no other client controls it. If another client (for example the `poimen` console) holds the controller, the tab is read-only and says why, with an explicit **Take over** button, never automatic. The mode button in the status bar toggles input and read-only per tab. Cmd+click (macOS) or Ctrl+click opens links, and Shift bypasses a pane application's mouse mode for selecting text. Dropped files type their quoted paths, and a pasted image is saved and its path typed.

<Screenshot src="tabs-dark.png" light="tabs-light.png" alt="An editor tab with a live Claude Code session next to a shell in a split" caption="A tab with two panes: a Claude Code session and a shell (demo data)." />

## Layouts and templates

A new space gets a **layout**: tabs and splits with a name and an optional command per terminal. poimen picks it in this order:

1. `layout` of the project file `.poimen/config.json` in the repository.
2. The **template** that matches the directory or the `origin` remote (`spaceTemplates`), which also sets the default agent and model.
3. `spaces.layout`, your own default. On the first start poimen writes one for you: an agent pane per installed agent CLI (`claude`, `copilot`, `opencode`) and a shell pane.
4. The built-in default.

Named layouts (`layouts`) can be shared by templates and edited under **Settings > Workspace > Layouts**: tabs with nested child tabs, a split tree per tab, and a preview. *Save current tab as layout...* in a tab's menu stores the tab you arranged. **Templates** has its own page, and both can be exported and imported under **Settings > General > Export & import**.

## Project files and trust

`.poimen/config.json` in a repository can hold a layout, presets, a `setup` and `teardown` command and named commands that show up in the command palette as *Project: ...* and *Preset: ...*. Because these run commands, poimen runs them only after you **trust** the exact file: a dialog lists every command and offers *Trust and run*, *Run without project commands* and *Cancel*. A changed file revokes the trust. **Settings > Workspace > Trusted projects** lists the trusted roots with a *Revoke* button. Every key, examples to copy and the trust prompt are in [The project file](/guide/project-file).

## Files of a space

The panel on the right and the editor beside a pane are described in [Files and editor](/guide/files).

## Changes view

The diff of a space, line comments for the agent, findings, commit, push, fetch and pull are in [Changes and review](/guide/changes).
