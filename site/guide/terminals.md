# Terminals

Every shell and every agent in poimen runs in a terminal that belongs to `poimen-server`, not to the window. The app shows a terminal as an editor tab and streams it while you look at it. This page covers what you can do in a terminal tab: splits, search, ports, images, input and read-only, and what happens when a tab closes or a terminal ends. How spaces, layouts and the sidebar work is in [Spaces and layouts](/guide/spaces).

<Screenshot src="tabs-dark.png" light="tabs-light.png" alt="An editor tab with a live Claude Code session on the left and a shell on the right, split side by side" caption="One tab, two terminals: a Claude Code session and a shell in a split (demo data, follows the site theme)." />

## Terminals and tabs

A space starts with the layout you configured, by default an agent pane per installed agent CLI and a shell. Shells and agents both open as editor tabs above the terminal area. A click on a row in the sidebar opens a preview tab (in italics, replaced by the next preview), a double click pins it, and a click on a pane that is already open activates its tab. Tabs close with the x or a middle click and reorder by drag.

- **New pane:** `Cmd/Ctrl+T` asks for the type, Terminal or an installed agent, and starts it in the directory of the space.
- **Background tabs keep running.** Only the active tab of each editor group streams. A tab you switch away from keeps its screen for a short while, so coming back is instant; after that the view lets go, and the terminal keeps running on the server.
- **The bottom panel** (`Cmd/Ctrl+J`) holds Output, Flow, Events and Log, not terminals. See [Agents](/guide/agents#subagents-and-the-flow-tab).

## Splits

There are two kinds of split, and both are in the context menu of a tab:

| You want | Do this | What happens |
|---|---|---|
| Two tabs side by side | **Split right** (`Cmd/Ctrl+\`) or **Split down** (`Cmd/Ctrl+Shift+\`) | The tab moves into a second editor group. The group needs at least two tabs. |
| A new shell next to a terminal in the same tab | **New pane to the right** or **New pane below** | The server adds a pane to the tab's split tree. The new shell starts in the pane's directory. |

Drag a tab onto another group's tab bar to move it there. The dividers between groups resize by drag or with the arrow keys, and closing the last tab of a group removes the group. A pane is open in one group at a time.

Inside a split tab:

1. Click a pane, or press `Cmd/Ctrl+Alt+Down` for the next pane and `Cmd/Ctrl+Alt+Up` for the previous one ([Keyboard shortcuts](/guide/shortcuts#tabs-and-panes)). The focused pane takes your input, the others are shown read-only.
2. Drag the divider to resize. The size is kept by the server, so the console and other windows see the same split.
3. Right-click a pane for **Open editor**, **Split right**, **Split down** and **Close pane**.

The split tree is server state: it survives a restart of the app and looks the same in the [`poimen` console](/guide/console).

## Find in a terminal

1. Focus the terminal and press `Cmd/Ctrl+Shift+F`, or run **Terminal: Find** from the command palette. On macOS it is also **Edit > Find in Terminal**.
2. Type in the **Find** field. The counter shows the match and the total, for example `1 of 2`.
3. `Enter` goes to the next match, `Shift+Enter` to the previous one. **Aa** matches case, **.\*** takes a regular expression.
4. `Escape` closes the bar.

The search covers what the terminal holds in the app: the screen and scrollback it received when the tab opened, plus everything since.

<Screenshot src="terminal-search-dark.png" light="terminal-search-light.png" alt="The find bar above a terminal with the query demo and the counter 1 of 2" caption="Find in a terminal with match case and regular expression toggles (demo data, follows the site theme)." />

## Listening ports

When a program in a terminal listens on a TCP port, for example a dev server, poimen shows it:

- **On the space card**, below the branch line, as a tag such as `:4200`. **Open** opens `http://localhost:4200` in your browser. The card shows at most three ports, local ones first, then by number. With more, a button such as **+5** follows the tags and opens a list of all of them.
- **In the tab tooltip**, which ends with `listening on 4200`. It names at most three ports and the number of the others: `listening on 3000, 4200, 5173 and 5 more`.

The server looks at the processes of each terminal about every ten seconds, so a new port can take a moment to appear. It reads them on Linux and macOS; Windows shows no ports. A port on a [remote machine](/guide/remote-machines) shows as `:4200 on build-box` with **remote** instead of **Open**: poimen does not forward ports.

<Screenshot src="terminal-ports-dark.png" light="terminal-ports-light.png" alt="A space card with a port tag :4200 and an Open button below the branch line" caption="A dev server in the tests terminal listens on port 4200; the card offers to open it (demo data, follows the site theme)." />

## CPU, memory and processes

On Linux and macOS a sidebar row shows the memory and the CPU load of a terminal's process tree, such as `340 MB` and `12% CPU` (percent of one core), and a space sums its terminals. Hover the memory to see whether it is measured as PSS or RSS. Windows shows neither.

Where a row shows these values, the activity button next to it (**Processes of** and the terminal's name) opens a popover with:

- **Processes**: each process of the terminal with its memory and CPU, read when you open it.
- **Memory peak** and **CPU peak**: the highest values of the last samples, with their time and the largest processes then. The server samples every ten seconds while a terminal runs a process and forgets the samples when it restarts.

A space card has the same button in its header (**Processes of** and the space's name) for all its terminals at once. A server that is too old to answer hides the button. Every sample is also written to the [samples file](#the-samples-file).

### The samples file

`poimen-server` appends each sample to `resources.jsonl` in its state directory, next to `server.json`, so other tools can read the load of your terminals without calling poimen. It is one JSON object per line with the time, the terminal, space, working directory, agent and session, memory, CPU and the three largest processes. The file is readable only by you, holds working directories and session ids, and stays on your machine. At 8 MiB it moves to `resources.1.jsonl` and a new one starts. The [protocol](https://github.com/GravionLabs/poimen/blob/main/docs/protocol.md#resource-samples-file) describes every field. Windows writes nothing.

## The model of an agent

A sidebar row of a Claude Code pane shows the size of its model as three bars of rising height, once Claude Code's hooks have reported the model: three filled for a large model (Fable, Opus), two for a medium one (Sonnet), one for a small one (Haiku). Hover them for the name and the model, for example *Opus 5.5* and *large*. A shell and an unknown model show no bars.

## Copy, paste, files and images

| Action | macOS | Windows and Linux |
|---|---|---|
| Copy the selection | `Cmd+C` | `Ctrl+Shift+C` |
| Paste | `Cmd+V` | `Ctrl+Shift+V` |
| Open a link or a file path | `Cmd`+click | `Ctrl`+click |

- **Select text** by dragging. When the program in the pane uses the mouse, hold `Option` (macOS) or `Shift` (Windows and Linux) while you drag.
- **File paths** in the output, such as `src/app.ts:12`, become links when the file exists. `Cmd`/`Ctrl`+click offers **Open in editor**, **Open in pane editor** and **Preview**, plus **Show in Changes** for a file with changes against the base branch. Panes on a remote machine get no file links.
- **Programs can write the clipboard, not read it.** Text a program copies with the escape sequence OSC 52, such as a selection in Claude Code on a remote machine, goes to the clipboard of the machine you sit at, up to 1 MiB. In the app this works in a visible tab opened for input. In the `poimen` TUI it works in the focused pane when the terminal you run the TUI in supports OSC 52. A program that asks for the content of the clipboard gets no answer.
- **Drop files** on a terminal to type their quoted paths. On a remote machine poimen sends the files there first.
- **Paste an image** (PNG, JPEG, GIF or WebP) to save it and type its path, so an agent can read it.
- **Inline images.** Programs that draw images with sixel or the iTerm image protocol show them in the terminal, up to 16 megapixels per image and 32 MB in all. The Kitty graphics protocol is not supported. They are shown live only: the server keeps no graphics, so a tab you open later, or after a restart, shows blank cells where an image was. The `poimen` TUI shows no images.

Details:

- **Selecting.** In an input tab a plain drag goes to a program that asks for the mouse (Claude Code dialogs, for example, highlight the dragged cells), otherwise it selects; `Option`+drag on macOS and `Shift`+drag on Windows and Linux always select. A read-only tab selects with a plain drag. The wheel scrolls the pane.
- **Links** found in plain text lose trailing `. , ; : ' "` and an unbalanced closing `)` or `]`; `Foo_(bar)` stays whole. Links open in your default browser.
- **Paste** sends a bracketed paste when the program asked for it.
- **Dropped files** are typed shell-quoted (single quotes; PowerShell quoting on Windows) and separated by spaces, as a paste; the terminal is highlighted while you drag over it.
- **A pasted image** (a paste with an image and no text) is saved as `paste/<unix ms>.<png|jpg|gif|webp>` in poimen's app cache directory and its quoted path typed. Files over 20 MiB and other types are refused, and files older than 24 hours are removed on each paste.
- **On a remote machine** a pasted image and dropped files (PNG, JPEG, GIF or WebP, at most 20 MiB each, no directories) go to the machine through its `poimen-server`, which keeps them for 24 hours, and the paths there are typed; the status bar shows the progress.

A read-only terminal types nothing: a drop or a pasted image is refused with a message.

## Input and read-only

One client at a time controls a terminal: its keys go in and its window size counts. Everyone else watches read-only. A tab opens **for input** when no other client controls the terminal.

- The tab that controls a terminal sets its size, so the output width follows the window. A read-only tab shows the terminal at the size of the client that controls it, clipped to the tab.
- The mode button in the status bar shows **Input** or **Read-only** (the tab shows `IN` or `RO`). Click it to switch the active tab. It is dimmed and disabled while another client controls the terminal.
- When another client takes the terminal later, the tab turns read-only with a banner; going back to input stays your action.
- `terminal.autoControl: false` in the [settings](/guide/settings#terminals-and-keys) opens every tab read-only.
- When another client, for example the `poimen` console, holds the terminal, the tab says *Read-only: another client controls this terminal* and offers **Take over**. poimen never takes over by itself.
- A read-only agent tab has a prompt bar above the terminal, so you can send a prompt without taking over. See [Agents](/guide/agents#prompts-and-starting-agents).

## Closing never ends a terminal

| You do | The terminal |
|---|---|
| Close a tab (**Close**, `Cmd/Ctrl+W`, **Close All Tabs**) | keeps running; the tab only lets go of it. Open it again from the sidebar. |
| Close or quit the window | keeps running in `poimen-server`. |
| **Close pane...** in the tab or sidebar menu | ends, after a confirmation that names the pane and warns when its agent is working or waiting. |

**Close pane** is the only way the app ends a terminal. The exceptions are in [Agents](/guide/agents#keeping-agents-running): hibernation of idle agents (off by default) and the cleanup of finished worker worktrees.

When a pane is closed elsewhere, its tab closes too and a notice says so. This covers the `poimen` console, another window, an agent through MCP and the server's worktree cleanup. A split tab that keeps other panes stays open. Tabs of a [remote machine](/guide/remote-machines) that is offline stay until poimen reads the machine again.

## Ended terminals

When the program in a terminal exits, the tab keeps its last screen and scrollback with a bar such as *Stream closed: the process exited with code 0*. You can still scroll, select and copy: right-click for **Copy**, or use `Cmd+C` or `Ctrl+Shift+C`.

A terminal whose process ended while the server was down comes back from its history after the restart: the bar says *the terminal ended; this is its history, read-only*. If an agent ran there and its harness can resume sessions, the sidebar row says **ended, can resume**, and the next time you open it for input poimen starts the agent again with its session.

## Claude Code's classic renderer

Terminals measure characters with Unicode 11 widths (emoji such as `✅` and `🚀` take two cells), like the server and Claude Code, so Claude's frames line up. Changing `/tui` while Claude runs, or narrowing a pane under the classic renderer, can still stack frames on top of each other in any terminal, because Claude moves up by the rows it counted before the reflow. Restart Claude or press `Ctrl+L` to redraw. `agents.claude.classicRenderer` in the [settings](/guide/settings#agents) turns the classic renderer on for every new terminal.

## When something goes wrong

| What you see | What to do |
|---|---|
| *Read-only: another client controls this terminal* | Click **Take over**, or leave the other client attached and use the prompt bar. |
| *Stream closed: poimen-server is not reachable; attaching again…* | poimen attaches again by itself a few times and shows the terminal read-only meanwhile. If the bar then says *Stream closed: the connection to poimen-server ended*, click **Reconnect**. |
| *Stream closed: the terminal produced output faster than poimen could read it* | Click **Reconnect**. The terminal kept running. |
| `Cmd/Ctrl+T` or another app shortcut types into the shell | On Windows and Linux a focused terminal keeps `Ctrl` keys for the program in it. Click the tab bar or the sidebar first, or use the [command palette](/guide/shortcuts#command-palette). |
| No port on the space card | The program may listen on a port only after it started; wait ten seconds. Ports are not read on Windows, and the details line of the card must be shown. |
| **Split right** is disabled in the tab menu | The group has only one tab. Use **New pane to the right** to split the terminal instead. |
| A pasted image or dropped file was not typed | The tab is read-only. Switch it to **Input** or **Take over**. |
