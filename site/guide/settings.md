# Settings

Settings are optional. They live in `~/.config/poimen/config.json` (comments are allowed) and apply without a restart. The gear at the bottom of the activity bar opens the **settings view** with a category tree (Appearance & Behavior, Workspace, Backend, General) and a search field (`Cmd/Ctrl+F`) that also finds single settings. Poimen writes only the entries you change there and keeps the rest of the file and its comments. UI state such as the sidebar width and the open tabs is kept by the app, not in this file.

## Appearance

<Screenshot src="schemas-dark.png" light="schemas-light.png" alt="The settings view with the appearance switch and the color scheme picker listing dark and light schemes with their palettes" caption="Settings > Appearance: the theme switch and the color scheme picker (demo data)." />

- `theme`: `light`, `dark` or `system`. The button in the top bar cycles them.
- `colorSchema`: a bundled scheme, or a pair `{ "light": "...", "dark": "..." }`. Bundled: `poimen` (default), `catppuccin`, `tokyo-night`, `dracula`, `gruvbox`, `one-dark`, `solarized` and more. Your own WezTerm color schemes go into `~/.config/poimen/themes/` and are picked up without a restart.
- `terminal.fontFamily`, `terminal.fontSize` (6 to 72), `terminal.scrollback` (default 10000) and `terminal.ghostty` and `terminal.kitty` to take font and colors from your Ghostty config (including `theme = <name>`) or `kitty.conf` (including `include`d themes).
- `sounds`: a tone or sound file for blocked and done agents.

## Terminals and keys

- `terminal.autoControl`: `true` (default) opens panes for input when nobody else controls them; `false` opens every tab read-only.
- `shortcuts`: an accelerator per action, for example `"toggleSidebar": "Ctrl+Alt+B"`. An empty string unbinds it. The `?` button in the status bar (`CmdOrCtrl+/`) lists all shortcuts with your bindings, and the command palette is `CmdOrCtrl+Shift+P`.

## Spaces and the sidebar

- `spaces.layout`, `layouts` and `spaceTemplates`: what a new space contains, see [Spaces and layouts](/guide/spaces#layouts-and-templates).
- `explorer.roots` and `explorer.showHidden`.
- `paneEditor.placement`: where the [pane editor](/guide/files#the-pane-editor) opens, `beside` (default) or `same-group`.
- `fileLinks.open`: what Cmd+click or Ctrl+click on a file path in a terminal does, `external` (default, a menu) or `pane-editor`.
- `sidebar.sort` (`manual`, `name`, `attention`, `recent`), `sidebar.groupWorktrees` and `sidebar.rows`, which says per row which tokens it shows (`state_icon`, `name`, `agent`, `branch`, `dirty`, `sync`, `pr`, `dir` and tokens your scripts set with `poimen-server report tokens`).

## Agents

- `harnesses`: the agent CLIs poimen can start, with their model and prompt arguments. `claude`, `copilot` and `opencode` are built in. `addDirArgs` (a template with `{dir}`, `--add-dir={dir}` for `claude` and `copilot`) gives an agent in a multi-repo task each worktree that is not under its directory; `opencode` has no such option and sees only its directory.
- `accounts`: named configuration directories per agent CLI, for example `{ "claude": [{ "name": "work", "dir": "~/.claude-work" }] }`. An entry is a name and a directory only, never a token; the directory is an absolute path or starts with `~`. The **Start agent** and **New pane** dialogs offer the accounts of the chosen agent: Claude Code then starts with `CLAUDE_CONFIG_DIR` set to the directory, for that agent only, and uses the login and settings found there. **Default** starts with your usual configuration. The tab tooltip names the account, and an agent resumed after hibernation keeps it. Sign in once in that directory yourself (`CLAUDE_CONFIG_DIR=<dir> claude`); poimen never reads or copies a login.
- `notify`: a command or URL for the agent states `blocked` and `done`, see [Notifications on your phone](/guide/installation#notifications-on-your-phone).
- `agents.silentAfter`, `agents.keepAwake`, `agents.hibernateAfter`, `agents.removeFinishedWorktrees` and `agents.claude.classicRenderer`, see [Agents](/guide/agents).
- `usage.claude`: show the Claude limits in the status bar.
- `limits.startGate`: from which use of your Claude and Copilot limits agents start no more agents, see [Agents](/guide/agents#tokens-and-claude-limits).
- `limits.pause`: lets running Claude agents wait near a limit, see [Agents](/guide/agents#tokens-and-claude-limits).
- `limits.signal`: stops working agents just before a limit, see [Agents](/guide/agents#tokens-and-claude-limits).
- `limits.budgets`: what opencode may spend per provider, in US dollars per `day` or `month`, for example `[{ "provider": "anthropic", "amount": 50, "period": "month" }]`. The status bar shows how much of it is used (with `usage.claude` on), from the cost opencode reports per message in poimen terminals; from 85 % of the amount (`limits.startGate.sevenDay`) a start of opencode with a model of that provider needs your confirmation, and agents and schedules are refused. With `limits.signal.enabled` and an `interruptInput` for `opencode` in `harnesses`, a working opencode is also stopped from 99 % on. Needs the current opencode plugin: use *Repair* in **Settings > Backend > Server** if it is offered.
- `github.agentActions` and `tasks`: see [GitHub and tasks](/guide/github).

## Machines, trust and console

<Screenshot src="settings-server-dark.png" light="settings-server-light.png" alt="Settings, Backend, Server: the version, state, socket and log of poimen-server, and the hook and MCP state of Claude Code and Copilot CLI" caption="Settings > Backend > Server: the server, and the hooks and MCP entries of your agents (demo data)." />

- `terminalHistory`: `{ "enabled": true, "perTerminalMiB": 8, "totalMiB": 256 }`. The server writes what each terminal prints to a file in its state directory (readable only by you), so a terminal can show its output after a reboot. **This stores terminal output on disk, including anything secret that appears on screen.** Set `enabled` to `false` (or use **Settings > Backend > Server**) to stop writing; logs that exist stay until their terminal is closed. Closing a terminal removes its log, and the server removes logs without a terminal when it starts. When a log passes `perTerminalMiB` the oldest output is dropped; `totalMiB` limits all logs together. Changes apply to new output without a restart.
- `snippets`: saved prompts and commands, `[{ "label": "Run the tests", "text": "cargo test", "enter": true, "target": "terminal" }]`. `target` is `terminal` (typed into the pane, with Enter unless `enter` is `false`) or `agent` (sent to the agent as a prompt, always submitted). They show in the command palette as `Snippet: <label>` and in the menu of a pane in the sidebar; an `agent` snippet is offered for agent panes only. Edit them in **Settings > Workspace > Snippets**. The `commands` of a project file are separate.
- `machines`: see [Remote machines](/guide/remote-machines).
- `trustedProjects`: managed by the trust dialog and **Settings > Workspace > Trusted projects**, never imported.
- `console.prefix` and `console.keys`: the TUI keys, see [Console](/guide/console#configuration).

<Screenshot src="settings-transfer-dark.png" light="settings-transfer-light.png" alt="Settings, General, Export and import: the buttons Export settings and Import settings below a note that trusted projects are never exported" caption="Settings > General > Export & import (demo data)." />

**Settings > General > Export & import** moves your settings to another machine as a JSON file. Import shows what it would add, change and remove before it writes anything.

The README keeps the complete list of every key and its rules.
