# Keyboard shortcuts

Most commands of poimen have a key, and every key can be changed. This page lists the keys poimen starts with, the two palettes that reach everything else, and how to change a shortcut.

`Cmd/Ctrl` means `Cmd` on macOS and `Ctrl` on Windows and Linux. `Alt` is `Option` on a Mac.

<Screenshot src="palette-dark.png" light="palette-light.png" alt="The command palette: a search field, the source tabs and a list of commands, each with its shortcut on the right" caption="The command palette lists every command with its shortcut (demo data, follows the site theme)." />

## Find any command

You do not need to learn the list below.

- `Cmd/Ctrl+Shift+P` opens the **command palette**: type a few letters of a command and press `Enter`. Each entry shows its shortcut.
- `Cmd/Ctrl+/` opens **Keyboard shortcuts**, the list of your current keys inside the app. The **?** button at the right end of the status bar opens it too.
- The menus hold the main commands: **File** (new terminal, close tab), **Edit**, **View** (sidebar, output panel, split, zoom, refresh), **Go** (command palette, next waiting agent, tab switching), **Window** and **Help**. On macOS they carry the same keys. The default keys follow VS Code.

## Keys and a focused terminal

A terminal needs most `Ctrl` keys for the program in it. So when a terminal has the focus:

- **On macOS** every `Cmd` shortcut still works: the app menu takes it before the terminal.
- **On Windows and Linux** shortcuts with `Ctrl+Shift` or `Ctrl+Alt` reach poimen, such as `Ctrl+Shift+P` (command palette) or `Ctrl+Alt+Right` (next tab), and so do **Recent Tab** (`Ctrl+Tab`), **Recent Tab (Back)** (`Ctrl+Shift+Tab`) and shortcuts with the `Super` key. Every other key, plain `Ctrl` ones such as `Ctrl+K` or `Ctrl+B` included, goes to the program. This also holds for keys you changed. For the other commands use the command palette.

## General

| Command | Keys |
|---|---|
| Command Palette | `Cmd/Ctrl+Shift+P` |
| Jump to… | `Cmd/Ctrl+K` |
| Keyboard Shortcuts | `Cmd/Ctrl+/` |
| Refresh | `Cmd/Ctrl+R` |

## Tabs and panes

| Command | Keys |
|---|---|
| New pane... | `Cmd/Ctrl+T` |
| Close Tab | `Cmd/Ctrl+W` |
| Close All Tabs | `Cmd/Ctrl+Shift+W` |
| Next Tab | `Cmd/Ctrl+Alt+Right` |
| Previous Tab | `Cmd/Ctrl+Alt+Left` |
| Recent Tab | `Ctrl+Tab` (also on macOS) |
| Recent Tab (Back) | `Ctrl+Shift+Tab` (also on macOS) |
| Open Pane Editor | `Cmd/Ctrl+Shift+E` |
| Quick Open (in a Pane Editor) | `Cmd/Ctrl+P` |
| Split Right | `Cmd/Ctrl+\` |
| Split Down | `Cmd/Ctrl+Shift+\` |
| Focus Next Pane (in a split tab) | `Cmd/Ctrl+Alt+Down` |
| Focus Previous Pane (in a split tab) | `Cmd/Ctrl+Alt+Up` |
| Terminal: Find | `Cmd/Ctrl+Shift+F` |
| Find in File (in an Editor) | `Cmd/Ctrl+F` |
| Replace in File (in an Editor) | `Cmd/Ctrl+Alt+F` |
| Go to Line (in an Editor) | `Cmd/Ctrl+G` |

Closing a tab never ends its terminal, see [Terminals](/guide/terminals#closing-never-ends-a-terminal). **Recent Tab** lists the open tabs, most recently used first: keep `Ctrl` held, press `Tab` again to step, and release `Ctrl` to open the selected tab; `Escape` cancels. **Next Tab** and **Previous Tab** go by position instead.

## View

| Command | Keys |
|---|---|
| Toggle Sidebar | `Cmd/Ctrl+B` |
| Toggle Output Panel | `Cmd/Ctrl+J` |
| Toggle Project Panel | `Cmd/Ctrl+L` |
| Toggle Project Files | not bound |
| Toggle Project Changes | not bound |
| Toggle Project Checks | not bound |
| Zoom In | `Cmd/Ctrl+=` |
| Zoom Out | `Cmd/Ctrl+-` |
| Reset Zoom | `Cmd/Ctrl+0` |

The three commands without a key are in the command palette; you can give them one on the Keyboard page.

## Agents

| Command | Keys |
|---|---|
| Next Waiting Agent | `Cmd/Ctrl+Shift+A` |
| Open Agents | `Cmd/Ctrl+Shift+B` |
| Send Selection to Agent (in a Diff or Preview) | `Cmd/Ctrl+Shift+K` |

## Command palette

`Cmd/Ctrl+Shift+P` opens it. It holds the commands of poimen, your snippets, GitHub actions, the commands of the project file, agent scripts and skills.

1. Type a few letters of what you want. The matched letters are marked.
2. `Up` and `Down` move, `Enter` runs the entry, `Escape` closes.
3. `Tab` and `Shift+Tab` switch between the tabs **All**, **Commands**, **Project**, **Scripts** and **Skills**. A tab without entries is not shown.
4. A command poimen found in the repository has **Hide**; `Shift+Delete` hides the selected one.

An entry that cannot run right now stays in the list, dimmed, with the reason as tooltip.

The palette is a compact popup (no dimming; a click outside closes it), centered on the editor area, or on the window when no tab is open. It follows a resize of the window or a panel while open, stays inside the window, and its top edge stays put while the list filters. Each row shows the title, with the letters your query matched highlighted, and the shortcut as a key cap. With an empty query the list is grouped under **Recent** (the last five entries you ran, kept with the window layout) and **Poimen**; with a query it is one ranked list, and in **All** each entry carries its source as a tag. The arrow keys skip the headings. The tab you used last is remembered until the app closes (**All** when that tab has no entries for the focused space).

## Jump palette

`Cmd/Ctrl+K` opens **Jump to…**, a list of agents and spaces to go to.

1. Without a query it shows **Needs you**, the agents that are blocked, failed or done with a warning and then those that are done and unread, and **Recent**, the spaces you used last.
2. Type to search the names, directories and branches of every terminal and space. `#12` finds the terminals and spaces whose name, branch or pull request has that number.
3. `Up` and `Down` move, `Enter` jumps, `Escape` closes and returns the focus.

A space on a machine that is not connected is shown, but cannot be chosen.

<Screenshot src="jump-dark.png" light="jump-light.png" alt="The jump palette with the group Needs you listing a blocked agent, and the group Recent listing spaces" caption="Jump to: the agents that need you first, then your recent spaces (demo data, follows the site theme)." />

## Change a shortcut

1. Open the settings (the gear in the activity bar, or **Open Settings** in the command palette) and go to **Workspace > Keyboard**.
2. Click **Record** next to the command and press the new keys. `Escape` cancels.
3. If another command already has the keys, the page says which one, and **Save** stays disabled. Pick another combination.
4. Click **Save**.

**Reset** brings back the default, **Clear** removes the key (the command is then **Unbound**, and you run it from the palette). Changes apply at once.

<Screenshot src="settings-keyboard-dark.png" light="settings-keyboard-light.png" alt="The Keyboard page of the settings: the groups General and Tabs and panes, each command with its keys and the buttons Record, Reset and Clear" caption="Every command can get another key on the Keyboard page (demo data, follows the site theme)." />

A shortcut needs `Cmd`, `Ctrl` or `Alt`, or is a function key (`F1` to `F12`) alone. A recorded `Cmd` on macOS or `Ctrl` elsewhere is saved as `CmdOrCtrl`, so the same setting works on every system.

The page writes only the entry you changed, to `shortcuts` in `~/.config/poimen/config.json`. You can edit it there too, with the command names of the app:

```json
{
  "shortcuts": {
    "newTerminal": "CmdOrCtrl+Shift+T",
    "toggleProjectChanges": "CmdOrCtrl+Alt+C",
    "refresh": ""
  }
}
```

An empty string unbinds a command. The names are `newTerminal`, `closeTab`, `closeAll`, `refresh`, `toggleSidebar`, `toggleOutput`, `toggleSpacePanel`, `toggleProjectFiles`, `toggleProjectChanges`, `toggleProjectChecks`, `openPaneEditor`, `quickOpen`, `splitRight`, `splitDown`, `focusNextPane`, `focusPreviousPane`, `zoomIn`, `zoomOut`, `zoomReset`, `commandPalette`, `jump`, `nextWaiting`, `openAgents`, `nextTab`, `previousTab`, `recentTab`, `recentTabBack`, `showShortcuts`, `find`, `findInFile`, `replaceInFile`, `goToLine` and `sendSelectionToAgent`.

## Fixed keys

These keys belong to a view and cannot be changed:

| Where | Keys | Does |
|---|---|---|
| Terminal (Windows, Linux) | `Ctrl+Shift+C` / `Ctrl+Shift+V` | Copy the selection / paste |
| Terminal find bar | `Enter` / `Shift+Enter` / `Escape` | Next match / previous match / close |
| Sidebar | `Up`, `Down`, `Home`, `End` | Move through spaces and terminals |
| Sidebar | `Right` / `Left` | Expand / collapse a space |
| Sidebar | `Enter` | Open the row |
| Sidebar | `F2` | Rename the focused terminal |
| Pane editor | `Cmd/Ctrl+S` | Save the file |

## When something goes wrong

| What you see | What to do |
|---|---|
| A shortcut types into the terminal instead of running | On Windows and Linux the focused terminal keeps every key without `Ctrl+Shift` or `Ctrl+Alt`, except the recent-tab keys and `Super` shortcuts. Open the command palette (`Ctrl+Shift+P`), click outside the terminal first, or give the command a `Ctrl+Shift` key. |
| **Save** stays disabled while recording | The keys are used by the command the page names. Clear that one first or pick other keys. |
| *A shortcut needs Cmd, Ctrl or Alt (a function key stands alone)* | Add a modifier; a plain letter belongs to the terminal. |
| **Reset** says *the default is used by* another command | Give that command another key first, then reset. |
| A key in `config.json` has no effect | An unknown command name, keys poimen cannot read, or keys another command already has are ignored, and the default stays. |
| **Quick Open** or **Find in File** does nothing | They work only inside a pane editor or a file editor; click into it first. |
