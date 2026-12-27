# Terminal UI (TUI)

`poimen` without arguments opens a full-screen text UI in your terminal: the spaces, tabs and terminals of the same `poimen-server` the app uses, with the agent status in a sidebar. Use it over ssh, on a machine without a desktop, from a phone, or next to the app. What you do in it goes through the server, so the app and the TUI always show the same layout, focus and agent status.

<Video name="console" poster="console-tui-dark.png" light="console-tui-light.png" alt="The poimen TUI with the space demo-api: the sidebar lists the agents api blocked on a permission, docs and tests working, and the three panes show their output, with the question Allow Bash: cargo test -p limits in the focused api pane" caption="Three demo agents in the TUI: api asks a permission, which is answered in its pane, and all three end done (demo agents, no account)." />

## Start

```sh
poimen
poimen --machine devbox   # the server of a configured machine
```

The TUI talks to a `poimen-server` and [starts one when none runs](/guide/console#the-server-must-run), except inside a poimen terminal. With `--machine` no local server is started, and the machine's own server is started on the machine when none runs there. [Console: Setup](/guide/console#setup) says where the binary is, how to run a server on a machine without the app and which server the TUI talks to; `poimen doctor` checks it. For one command at a time, such as in a script, use the [CLI](/guide/console#the-cli).


## The screen

The screen has three parts:

- **Sidebar** (left): the spaces, the tabs of a space that has more than one terminal, and the terminals with their agent status, as in the app. Spaces of linked git worktrees sit below the space of their main checkout. A terminal that turns **blocked** while it is not on screen rings; one that turns **done** counts as unread until you look at it.
- **Tab bar and panes**: the tabs of the focused space, and the split tree of the focused tab with borders.
- **Status line** (bottom): the focused terminal and its mode (`control`, `observing`, `exited with <code>`), how far it is scrolled back and how many terminals wait to be seen. After the prefix it lists the keys; it also shows questions (take over, close) and config warnings.

The focused pane is attached as the **controller**: your keys go to it, and its size follows your terminal window. The other visible panes **observe**. If another client (the app, another TUI, `poimen attach --control`) already controls the focused terminal, the TUI observes it and asks `take over? [y/N]`. It never takes over without your answer, and when someone takes it from you, it falls back to observing.

<Screenshot src="takeover-dark.png" light="takeover-light.png" alt="A shell tab in the app opened read-only: the banner Read-only: another client controls this terminal with the button Take over, and the status bar showing the mode Read-only" caption="While the console controls a terminal, the app shows it read-only and takes it over only on Take over (demo data, follows the site theme)." />

Leaving the TUI never ends anything: detach only releases the attachments. Terminals, agents and the server keep running, and you get them back with the next `poimen` or in the app.

## Keys

Every TUI key follows a **prefix**, `Ctrl+B` by default (as in tmux). Press the prefix, release it, then the key. Every key without the prefix goes to the focused terminal unchanged, so the shortcuts of Claude Code, vim and others keep working. Pressing the prefix twice sends it once to the terminal.

| Keys | Action | `console.keys` name |
| :-- | :-- | :-- |
| prefix `d` | Detach: leave the TUI, everything keeps running. | `detach` |
| prefix `:` | Open the [command palette](#command-palette). | `palette` |
| prefix `N` | Open the [notification list](#notifications). | `notifications` |
| prefix `b` | Show or hide the sidebar. | `sidebar` |
| prefix `Down` / `Up` | Next or previous terminal of the sidebar. | `next` / `previous` |
| prefix `c` | New tab with a new terminal in the focused space. | `new_tab` |
| prefix `n` / `p` | Next or previous tab. | `next_tab` / `previous_tab` |
| prefix `&` | Close the focused tab and its terminals. | `close_tab` |
| prefix `%` | Split the focused pane, new terminal on the right. | `split_right` |
| prefix `"` | Split the focused pane, new terminal below. | `split_down` |
| prefix `x` | Close the focused pane's terminal. | `close_pane` |
| prefix `h` `j` `k` `l` | Focus the pane to the left, below, above, to the right. | `focus_left` … `focus_right` |
| prefix `H` `J` `K` `L` | Move the border of the focused pane by 5 %. | `resize_left` … `resize_right` |

Closing a tab or a pane ends its terminals; this is the one place in the TUI where something stops, and only on your key.

## Mouse

- A click on a terminal in the sidebar or on a pane focuses it.
- The wheel scrolls the scrollback of the pane under the pointer. When the program in the terminal asks for the mouse (or for alternate scrolling on its full-screen view), the wheel goes to that program instead. Typing scrolls back to the bottom.

## Command palette

Prefix `:` opens a list of the actions that have no key of their own. Type to filter: the characters of the query must occur in this order in the entry, and a prefix of a word ranks above word starts (`dl` finds `deliver-log`), which rank above scattered characters. Without a query the five entries you ran last come first (kept in `~/.local/state/poimen/console.json`). Move with `Up`/`Down` or `Ctrl+P`/`Ctrl+N`, `Enter` runs the entry, `Esc` closes the palette, `Ctrl+U` clears the input.

| Entry | What it does |
| :-- | :-- |
| `Space: New` | Asks for a directory and creates a space there with the layout of the project file, template or default, as in the app. The input starts at the parent of the focused space; `Tab` completes directories, `~` is your home. |
| `Space: Rename`, `Space: Close` | Rename or close the focused space (closing asks first). |
| `Tab: New` | A new tab in the focused space. |
| `Terminal: Rename`, `Terminal: Close` | Rename or close the focused terminal (closing asks first). |
| `Task: Start from issue` | Reads the open issues of the space's GitHub repository through `gh`, lets you filter and pick one and, when there are several, a task mode. Then it creates the task worktree and a space on it that runs the mode's command, like the [task picker](/guide/github) of the app. Local server only, not with `--machine`. |
| `Project: <name>` | Runs a command of the space's [project file](/guide/spaces) (`(agent)` marks an agent command). Local server only, not with `--machine`. |
| `Preset: <name>` | Opens a preset of the project file in new tabs, as in the app: one tab for `panes[]`, one per entry (nested ones included) for `tabs[]`. Local server only, not with `--machine`. |

The palette shows only what fits: without a focused space only `Space: New`.

**Trust.** When a project file has commands you have not trusted yet, the palette shows them with their hash and asks: `t` trusts them (and remembers the hash), `w` creates the space without the commands, `Esc` or `n` cancels. This is the same trust check as in the app; a changed file asks again.

## Notifications

Prefix `N` lists what happened while you were elsewhere: agents that are blocked, done or in error. `Up`/`Down` (or `k`/`j`) move, `Enter` focuses the terminal of the entry, `Esc` or `q` closes the list. Opening a terminal clears its ring and unread mark. The console sends no system notifications.

## Configuration

The TUI reads the user config `~/.config/poimen/config.json`, the same file as the app ([Settings](/guide/settings)). A change to the file or to a color scheme in `~/.config/poimen/themes/` applies while the TUI runs: keys, sidebar and colors. The status line says `config reloaded`; while the file is not valid JSON, the TUI keeps the last valid configuration and says why there. Two changes need a restart:

- the entry in `machines` of the machine a `--machine` TUI talks to,
- anything in a `~/.config/poimen` directory that did not exist when the TUI started, because it is not watched.

```json
{
  "console": {
    "prefix": "C-a",
    "keys": {
      "split_right": "|",
      "split_down": "-",
      "detach": "q"
    }
  },
  "sidebar": {
    "sort": "attention",
    "groupWorktrees": true
  },
  "colorSchema": "my-wezterm-scheme"
}
```

- **`console.prefix`**: the prefix key. Default `C-b`.
- **`console.keys`**: the keys after the prefix, by the names in the [key table](#keys). Keys you leave out keep their default.
- **Key syntax**: `C-a` or `ctrl+a` (Ctrl), `M-x` or `alt+x` (Alt), `S-tab` (Shift), a single character (`d`, `%`, `|`), or a name: `up`, `down`, `left`, `right`, `pageup`, `pagedown`, `home`, `end`, `enter`, `tab`, `esc`, `backspace`, `space`. Case matters for characters (`H` is not `h`).
- **Invalid entries** warn in the status line, at start and at a reload, and keep the defaults: an unknown key or action keeps that one default; two actions on one key, or an action on the prefix, keep all default keys.
- **`sidebar.rows`, `sidebar.sort`, `sidebar.groupWorktrees`** work as in the app, also the row tokens `branch`, `dirty`, `sync` and `pr` (`pr` needs `gh`).
- **`colorSchema`**: a scheme of your own in `~/.config/poimen/themes/` colors the panes. With a bundled scheme (or none) the TUI keeps the colors of the terminal it runs in.

## Inside a poimen terminal

You can run the TUI inside a terminal that poimen itself manages, for example in a shell tab of the app. It never attaches to the terminal it runs in, so it cannot loop into itself; that terminal shows in the sidebar but cannot be focused.

## Attach from a phone

A phone with an ssh client is enough to watch and steer your agents. The console runs on the machine, the phone only shows it, and nothing listens on a new port. The phone must reach the machine's ssh server, for example in the same network or over your VPN.

The examples call `.local/bin/poimen`, where **Install** of the app puts it: a command over ssh often does not have that directory on its `PATH`. With a package install write `poimen` instead; on the rc channel the name is `poimen-rc`.

### Set up ssh

**Termux** (Android):

```sh
pkg install openssh
ssh-keygen -t ed25519
ssh-copy-id me@devbox
```

**Blink Shell** (iOS, iPadOS): run `config`, create a key under the keys section and add your machine as a host that uses it (here `devbox`). Add the public key to `~/.ssh/authorized_keys` on the machine.

In both apps you then connect with the same commands.

### Open the TUI

```sh
ssh -t me@devbox .local/bin/poimen
```

`-t` gives the TUI a terminal. Press the [prefix](#keys) with the Ctrl key of the app's extra key row (`Ctrl`, then `b`); prefix `b` hides the sidebar, which helps on a narrow screen, and prefix `d` detaches. The focused pane takes the size of the phone while the TUI controls it. When the app on your desktop controls that terminal, the TUI only observes until you answer `take over?` with `y`. Detaching or losing the connection ends nothing.

### List and prompt without the TUI

```sh
ssh me@devbox .local/bin/poimen ls
ssh me@devbox '.local/bin/poimen prompt t36 "run the tests again"'
```

[`poimen ls`](/guide/console#poimen-ls) shows the spaces, the terminal ids and which agent is blocked or done. [`poimen prompt`](/guide/console#poimen-prompt) sends the next task to an idle agent and is refused while it is working or blocked; answer a blocked agent in the TUI.

To hear about it without looking, see [Notifications on your phone](/guide/installation#notifications-on-your-phone).

## What the TUI does not do (yet)

See [What the console does not do](/guide/console#what-the-console-does-not-do-yet): the GitHub, Changes, Flow and Runs views are only in the app, there is no settings dialog, and the TUI cannot switch machines while it runs.
