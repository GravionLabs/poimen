# ADR 0042: Own backend, one poimen binary and built-in GitHub views and harnesses

- Status: Accepted (owner decision 2026-12-27)
- Date: 2026-12-17
- Issues: #2146
- Supersedes: [ADR 0003](0003-own-terminal-backend-without-herdr.md)
- Supersedes: [ADR 0004](0004-native-views-for-herdr-plugins.md)
- Supersedes: [ADR 0005](0005-github-views-and-agent-harnesses.md)
- Supersedes: [ADR 0006](0006-poimen-console-with-herdr-scope.md)
- Builds on: [ADR 0007](0007-plugin-system-with-sandboxed-worker-and-view-contexts.md)
- Builds on: [ADR 0009](0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md)
- Builds on: [ADR 0015](0015-terminal-history-log-on-disk.md)
- Not built: the offer of the app to link `poimen` into `/usr/local/bin` on macOS.

This ADR consolidates the decisions in force in the ADRs it supersedes. It decides nothing new.

## Context

poimen began as a GUI over herdr. The base decisions came in steps.

- **What poimen used of herdr (ADR 0003).** The workspace, tab and pane lists and changes, a `herdr terminal session` child process per live terminal, the event subscription and the theme. Behind them: a persistent PTY server, a headless terminal emulator, the workspace/tab/pane model and agent detection with a status. The cost: a CLI child per terminal, dropped early frames, resubscribing on every pane-set change, protocol drift between versions and frames parsed twice. herdr's status came from screen heuristics, regex rules per agent CLI that broke when its UI changed. So poimen got its own backend; herdr stayed as a second one until the own one covered what poimen used. That model was flat: spaces with terminals, while splits, tabs and editor groups stayed in the app. A TUI and a CLI were out of scope.
- **The plugin view contract (ADR 0004).** poimen ran the GravionLabs herdr plugins and rendered native views for two of them from a `data` command that printed JSON. It was dropped (ADR 0005): it depended on herdr, it needed Node and the plugin install on every machine only to show what `gh` and `git` deliver, and the wanted features needed poimen's tabs, sidebar, palette, settings and terminal spawning. poimen built those features in and removed its herdr plugin integration (#234). The plugins stay maintained for herdr users.
- **The console (ADR 0006).** The flat model and the missing CLI left poimen tied to the desktop, and agents could not steer other agents. An earlier plan of a CLI and single-terminal attach only was replaced by a console with the scope of herdr. To give app and TUI the same tabs and splits, the layout moved into the server: protocol 3 to 4, with one server tab per existing terminal so that nothing changed visibly until a split. `poimen-server integration` stayed as a deprecated alias of `poimen integration`, and the herdr backend went into maintenance only.
- **The end of herdr.** The herdr backend was removed (#174). `poimen-server` is the only backend.

Later ADRs changed parts: ADR 0007 the plugin system, ADR 0009 who owns the PTYs and which terminals survive a server update, ADR 0015 what is kept of a terminal's output.

## Decision

### The backend

- `poimen-server` is poimen's own backend and the only one. One server per user, with its socket under the user's runtime directory (Windows: a named pipe). It owns terminals, spaces, tabs and the split tree. The backend owns state: no client stores pane or process state of its own.
- The PTYs (`portable-pty`) live in one `poimen-pty-host` per terminal, and the server is their client (ADR 0009). Each terminal gets `POIMEN_SOCKET` and `POIMEN_TERMINAL_ID` in its environment.
- The app starts the server when it is absent. No client stops it on its own: closing the app or the TUI, or detaching, closes only the view, and terminals and agents keep running. A stop or restart is an action the user confirms; the one exception is the automatic restart of an outdated server that loses nothing (ADR 0009, amendment).
- The protocol is versioned NDJSON with requests, responses and an event stream. All wire shapes live in `poimen-protocol`, with parsing tests; a client checks the version through `ping`.
- The server keeps a headless terminal grid (`alacritty_terminal`) with a configurable scrollback limit. `terminal.attach` returns a snapshot (screen and scrollback as ANSI) and then streams raw PTY bytes; a sequence number ties the two, so no output is lost. A terminal has any number of observers and one controller, and taking over is explicit.
- The space list persists across server restarts.

### Agent status

- Agent status comes from reports of the agents' hooks, not from screen heuristics.
- Hooks report to `terminal.report_agent` with a sequence number, and stale reports are dropped. A hook does nothing outside a poimen terminal and never blocks the agent (short timeout, exit 0).
- `poimen integration install|uninstall|status` writes the hook next to existing ones. The hooks call `poimen-server hook ...`, so the daemon is the only binary they need.

### One `poimen` binary

| Binary          | Role                                      | On the `PATH` |
| --------------- | ----------------------------------------- | ------------- |
| `poimen-app`    | Tauri GUI                                 | no            |
| `poimen`        | TUI (no arguments) and CLI (subcommands)  | yes, the only one |
| `poimen-server` | daemon, hooks (`hook`, `report`)          | no            |

- `poimen` is a second client of `poimen-server`, over the same documented protocol and `poimen-client`. It is built by the crate `poimen-console`; only that crate depends on ratatui and crossterm.
- The app bundle ships `poimen` next to `poimen-server`. Linux has the packages `poimen` (app, server and console) and `poimen-cli` (console and server, for machines without a desktop). On Windows the installer adds the console directory to the user `PATH`; on macOS the app offers to link `poimen` into `/usr/local/bin` (not built). The identifier stays `dev.gravionlabs.poimen`.
- The CLI has `ls`, `new`, `send`, `prompt`, `status` and `attach`, with `--json` on every read command. `prompt` follows the rules of `agent.prompt`: refused while the agent is working or blocked. The socket is `POIMEN_SOCKET` inside a poimen terminal, else the default path of `poimen-protocol`.
- `poimen attach` observes by default; `--control` takes input and `--takeover` takes over another controller. It sends the snapshot first, then raw bytes, and restores the local terminal on detach, exit and signals.
- The controller sets the PTY size; observers render at that size, clipped or padded.
- The TUI has one prefix key (default `Ctrl+B`; `console.prefix` and `console.keys` of the user config), followed by a key for splits, tabs, focus, palette and detach. The prefix twice sends it to the terminal; every other key goes to the focused terminal unchanged. `prefix d` detaches, in the TUI and in `poimen attach`.
- The TUI has a sidebar of spaces (agent status, name, branch, the app's `sidebar.rows` tokens; it can be hidden), a tab bar, the split tree of the active tab and a status line. It draws each visible leaf from its own `alacritty_terminal` grid fed by `terminal.attach`, controls the focused one and observes the others, and never takes over another client's controller without `--takeover` or a confirmation.
- The TUI palette creates, closes and renames spaces, tabs and terminals, starts tasks and runs project entries, setup and teardown behind the same trust check as the app. Blocked and done agents are marked on rows and tabs and listed.
- App-only, never in the TUI: GitHub views, Changes, Flow, Deliver, the settings view and color scheme editing.
- The console supports Windows. Its tests run against a fake server on a temporary socket; tests stay read-only toward the user's server.
- `events.subscribe` takes an optional `client: {kind: "app"|"tui"|"cli", pid}`. The server reports the connected kinds in `ping` and emits `server.clients_changed`; the automatic restart of ADR 0009 reads them.

### Layout in the server

- The server owns the tabs and the split tree of each space and persists them with the spaces in `server.json`. A `Tab` is `{tab_id, space_id, name, root}`; a node is a terminal or a split `{split_id, direction, ratio, children}`. Fields that later ADRs add (for example `placement`, ADR 0010) are theirs.
- `split_id` is assigned by the server, unique, stable for the life of the split, persisted with the tree and never reused. Splits are addressed by it, not by a path; an unknown one is an error. The tab order lives in the server.
- `terminal.create` without a tab creates one. Closing a terminal, or its exit, removes its leaf and collapses the split; the last terminal of a tab closes the tab (a scheduled run keeps its tab, ADR 0020). After a restart the server drops leaves whose terminals are gone, and empty tabs; which terminals survive is ADR 0009, what is kept of an ended one ADR 0015. A layout change and its events happen under the same lock as the terminal change.
- Focus is shared: the last client that focuses wins. A client that only views sends no focus.
- The app's editor groups stay UI state and hold the app-only tabs. A server tab is one editor tab whose split tree the app renders from the server state; the app keeps no split sizes of terminals.
- The server applies a space's layout on `space.create {name, cwd, layout_from?, trust?}`. Precedence: a task's command (root pane), the project file, the deprecated `.agents/herdr-layout.json`, the template (ADR 0011), `spaces.layout`, the default.
- **Trust handshake.** `space.create` without `trust` and with untrusted commands in the project file answers `trust_required` (root, files, hash, commands) and creates nothing. The client asks the user and calls again with `trust` (the hash) or without the commands. On trust the server writes the hash to `trustedProjects` of the user config, with the comment-keeping writer that every writer of `config.json` uses after reading it again. A hash that no longer matches asks again.

### Shared code and client kinds

- Tauri-free shared code (layout, trust, templates, remote machines, project file, tasks, worktrees, GitHub client, read-only git helpers, harnesses, child `PATH` and the settings these need) lives in `poimen-core`, used by the app, the console and the server. Tauri commands, watchers that emit Tauri events and the backend implementations stay in the app crate. Functions of `poimen-core` that need the server take a small trait of that crate, which `poimen-client` implements.
- Setup runs in a terminal of the new space. Teardown and task cleanup are client-side, except the cleanup of finished worktrees (ADR 0041).
- `gh` and `git` run in the client for task starts and worktrees, not as server requests.

### GitHub and harnesses

- All GitHub access goes through the `gh` CLI (`gh api` for REST and GraphQL), started with the login-shell `PATH` (on Windows the program lookup honours `PATHEXT`). poimen stores no token and has no OAuth flow; the user's `gh auth` is the login. The anonymous release download of ADR 0013 is the one access without `gh`.
- One shared client detects the repository of a directory, caches answers for 30 s (REST with ETag) and reports a missing or logged-out `gh` as one state that the views show. ADR 0030 keeps the same rules for Azure DevOps.
- The agents poimen can start are entries of a harness registry (`command`, `modelArgs`, `promptArgs`, `models`, `defaultModel`; later ADRs add fields). Each is an argv template, never a shell string: placeholders expand into single arguments. Users add or override entries in the settings.

### Built-in features

- GitHub views, harnesses, tasks and diff review are built into poimen. Each feature lives in its own folders and registers in the shared command palette, editor tabs, activity bar and settings instead of adding its own entry points. Behaviour that differs between users or skills is configuration (task modes, prompt templates, reported pane tokens), not code.
- The plugin system is ADR 0007.

## Consequences

- One implementation per feature, without herdr, Node or installed plugins; the GitHub views need only `gh` and `git`.
- poimen maintains a PTY server, its protocol and the hooks. A change of an agent's hook API needs an update in poimen.
- A state that an agent does not report stays invisible; there is no screen fallback.
- App and TUI show one layout of a space.
- A protocol version change is breaking between app and server. They are released together, and replacing an older running server is the restart described above.
- poimen ships, signs and packages several binaries on three operating systems.

## Alternatives

The superseded ADRs record what they rejected. The main ones:

- PTYs inside the app process: closing or crashing the app would end every agent.
- Screen heuristics for agent status: they break on every UI change of an agent CLI.
- A layout per client, or cells rendered by the server: different arrangements in app and TUI, or a larger protocol and a second rendering path.
- A CLI and single-terminal attach only, or tmux-style passthrough: no sidebar with agent status, no tabs or splits.
- Modal keys, or shortcuts without a prefix: harder to learn, or colliding with agent TUIs.
- Task starts and worktrees as server requests: the daemon would run `gh` and `git` with the user's login.
- Keeping herdr or its plugins: bound to herdr and Node, two places per feature.
- An own GitHub token or OAuth app: token storage per platform and a second login next to `gh`.
- Shell strings for harness commands: they break on Windows quoting and turn prompts into injection risks.
