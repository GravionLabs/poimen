# Getting started

This page takes you from a fresh install to a first agent working in a space. [Installation](/guide/installation) has the steps per system.

## How the pieces fit

poimen is a window. The terminals, and the agents running in them, belong to `poimen-server`, a small background service the installers bundle. poimen starts it when nothing answers and never stops it without asking, so closing the window or a tab leaves every terminal and agent running. The same server also serves the [`poimen` console](/guide/console), so you can watch the same terminals from a shell or over ssh.

## First start

1. Start poimen. The status bar shows **poimen connected** and the sidebar lists your spaces (none yet).
2. **Set up poimen** opens with six steps. Each can be skipped, and writes only what you choose:
   - **Tools**: whether `git`, `gh`, the `gh` login, `claude` and `copilot` are there, with the command that closes a gap. poimen runs `gh auth status` and nothing else; it signs in nowhere.
   - **Agent**: the agent a new space starts: Claude Code, Copilot CLI or opencode, whichever is installed.
   - **Appearance**: theme and color scheme.
   - **Integrations**: the agent hooks and the MCP entry. The hooks are how poimen knows whether an agent works, waits or is done.
   - **Notifications**: the sounds for an agent that is blocked or done, and the system notifications (all of them, when blocked, when failed, when done), each on or off.
   - **Space**: finish, or finish and open **New space**.

   **Set up later** closes it; **Open Setup** in the command palette or under **Settings > General > Setup** brings it back.
3. Create your first space. While there is none, a start page offers *Add repository...*, *Start task from issue...*, *Set up agents* and the command palette. The **+** button in the Spaces header takes a directory (completes as you type, or use *Browse*) and a label.

<Screenshot src="start-page-dark.png" light="start-page-light.png" alt="The start page while there is no space: the heading No spaces yet, the buttons Add repository, New space and Start task from issue, and below them Set up agents and Command palette" caption="Without a space, the start page offers the first steps (demo data, follows the site theme)." />

A space is one project directory with its terminals. If a repository has a project file (`.poimen/config.json`), poimen asks before it runs anything the file contains, see [Spaces and layouts](/guide/spaces#project-files-and-trust).

## Your first agent

A new space opens with the layout you configured, by default a shell and an agent pane per installed agent CLI. In a shell pane, right-click the pane and pick **Start agent...**, or start `claude` or `copilot` yourself. Once its hooks have reported, the sidebar row shows the agent and its status.

Leave the tab and do something else. When the agent needs you, its tab and sidebar row ring; when it is done, the row counts as unread. `CmdOrCtrl+Shift+A` jumps to the next waiting agent. More in [Agents](/guide/agents).

## Where to go next

- [Spaces and layouts](/guide/spaces): sidebar, tabs, splits, templates and the project file.
- [Files and editor](/guide/files): the Project panel, the pane editor and file preview.
- [Agents](/guide/agents): status, attention, prompts, subagents, tokens and hibernation.
- [GitHub and tasks](/guide/github): pull requests, issues, milestones and starting a task from an issue.
- [Runs](/guide/runs): the deliver loop and other agent runs.
- [Remote machines](/guide/remote-machines): spaces and agents on another computer over ssh.
- [Console and MCP](/guide/console): the `poimen` TUI and CLI, and the MCP server for agents.
- [Settings](/guide/settings): the options you will change first.
