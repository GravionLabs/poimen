# The poimen window

A tour of the window: what each part is called, what it does and where to read more.

<Screenshot src="window-dark.png" light="window-light.png" alt="The poimen window: the activity bar on the far left, the Spaces sidebar with four space cards and two remote machines, an agent pane in an editor tab with a prompt field and a shell split beside it, the Output panel below it, the Files panel of the space on the right and the status bar at the bottom" caption="The window with an agent pane, the bottom panel and the space panel (demo data, follows the site theme)." />

| Part | Where | What it does |
|---|---|---|
| Activity bar | Far left | Switches the sidebar between Spaces, Explorer and Notifications, and opens the Agents, GitHub, Runs and Scripts tabs and the settings |
| Sidebar | Beside the activity bar | The spaces as cards with their panes, the agent of each pane and its status, and the remote machines below. See [Spaces and layouts](./spaces) |
| Editor tabs | Middle | A pane opens as a tab with a live terminal; a tab with several panes shows its split. Closing a tab never ends a terminal. See [Terminals](./terminals) |
| Prompt field | Above an agent's terminal | Sends a prompt to the agent without typing into the terminal. See [Agents](./agents) |
| Bottom panel | Below the tabs | Output, Flow, Events and Log of the active agent (`Cmd/Ctrl+J`). See [Agents](./agents#subagents-and-the-flow-tab) and [Objective runs](./objective-runs) |
| Space panel | Right | The files, the changes and the checks of the active space. See [Files and editor](./files) and [Changes and review](./changes). In a window too narrow for it, only its rail stays, and the sidebar gets narrower next; a wider window brings both back |
| Status bar | Bottom | The connection to `poimen-server`, the current milestone, the usage limits, the number of waiting agents and the terminal of the active tab |

## How it works

```
┌──────────────── poimen (app) ──────────────────┐
│ sidebar: spaces / terminals / agent status     │ ◄── events
│ tabs: a live terminal for the active tab       │ ──► requests, attach
└───────────────┬────────────────────────────────┘
                │ one socket (a named pipe on Windows)
                ▼
          poimen-server  (owns the terminals, one per user,
                          started by poimen, outlives the app;
                          agent status from the agents' hooks)
```

- **The server keeps the terminals.** The installers bundle `poimen-server`. poimen starts it in the background when nothing answers, and stops it only after you confirm, for example to restart an outdated server or with *Quit poimen and stop server*. Closing poimen, or a tab, only closes the view: the terminal and its agent keep running. The `poimen` [console](./console) is a second client of the same server.
- **Agent status needs hooks.** Claude Code, Copilot CLI and others report working, blocked, error and done through hooks, see [Agents](./agents#status-from-hooks).
- **Your settings** are in `~/.config/poimen/config.json`, see [Settings](./settings). What the window looks like (open tabs, sizes) is kept by the app itself.

## Top bar and status bar

- At the bottom left of the window a button with the app icon opens the **command palette**, like `Cmd/Ctrl+Shift+P`; hover it for the shortcut.
- The thin bar at the top has the buttons of your [pinned scripts](./scripts#script-buttons-in-the-toolbar), the **theme** button on the right (auto, sun or moon for system, light and dark; a click cycles them) and the **Output** button for the bottom panel.
- The **status bar** at the bottom shows the server connection (*connected*, *reconnecting* when the app lost the server, *unreachable* when a read failed, each with the reason), the versions of the app and the server, the number of waiting agents (a click opens the next one), the usage limits, `awake` while the computer is [kept awake](./agents#keeping-agents-running), the running [runs](./runs) and, for the active tab, the pane id, the [input mode](./terminals#input-and-read-only) and the terminal size.

## The views of the activity bar

| View | What you find there |
|---|---|
| Spaces | [Your spaces and their terminals](./spaces), on this computer and on [remote machines](./remote-machines) |
| Explorer | The folders of your spaces, with Git actions such as fetch and pull. See [Changes and review](./changes) |
| Notifications | The agents that turned blocked or done, with **Mark all read**, and the active write grants of agents that lead others ([MCP server](./mcp)) |
| Agents | [The agent board](./agent-board): every agent by what it needs |
| GitHub | [Pull requests, issues and milestones](./github), and starting a task from an issue |
| Runs | [Deliver loops and other agent runs](./runs) |
| Scripts | [Agent scripts and bots](./scripts) |
| Settings | [The settings](./settings), at the bottom |

## Two keys to remember

- `Cmd/Ctrl+Shift+P` opens the **command palette**: type a few letters of what you want to do. Where this guide says "run the command …", it means this.
- `Cmd/Ctrl+K` opens the **jump palette**: type a few letters of a space, a pane or an agent to go there.

All keys are in [Keyboard shortcuts](./shortcuts).

## Where to start

New here? [Install poimen](./installation), then follow [Getting started](./getting-started) to your first agent. Something does not work? See [Questions and answers](./faq).
