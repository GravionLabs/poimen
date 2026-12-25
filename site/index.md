---
title: poimen
template: splash
head:
  - tag: title
    content: poimen
hero:
  image:
    file: ./src/assets/icon.png
    alt: The poimen app icon
  actions:
    - text: Download
      link: /download
      variant: primary
    - text: Read the guide
      link: /guide/
      variant: secondary
    - text: Source on GitHub
      link: https://github.com/GravionLabs/poimen
      variant: secondary
vpHero:
  name: poimen
  text: One window for all your AI coding agents
  tagline: Run Claude Code, Copilot CLI and friends side by side, see who needs you, review their work, and never lose a terminal.
  backdrop: true
features:
  - title: Terminals survive
    details: Close the app, update it, let it crash; your agents keep running.
    link: /guide/terminals
  - title: Remote machines
    details: Spaces and agents of another computer, over SSH, no open port.
    link: /guide/remote-machines
  - title: One server, two clients
    details: The desktop app and the poimen console see the same terminals.
    link: /guide/console
  - title: Agents lead agents
    details: An MCP server lets an agent start, watch and prompt others.
    link: /guide/mcp
  - title: Any harness
    details: Claude Code, Copilot CLI, Gemini CLI, Codex CLI, opencode or your own.
    link: /guide/agents
  - title: Review like a PR
    details: Diff, line comments back to the agent, commit and push.
    link: /guide/changes
---

<Video name="app-tour" poster="sidebar-dark.png" light="sidebar-light.png" alt="The poimen window with the Spaces sidebar as cards: poimen working, billing-api waiting for permission, docs done and infra idle, each with its panes and agent status, and two remote machines below" caption="The poimen window: space cards on the left with working, waiting and done agents, and remote machines below (demo data, follows the site theme)." />

## What is poimen

*Poimen* (ποιμήν) is Greek for shepherd: `poimen-server`, bundled with the installers, keeps your terminals and agents running, and the desktop app and the `poimen` console are the windows you watch and steer them through.

## A look around

<Tabs>

<TabItem label="Spaces">

The sidebar lists the spaces as cards with their panes, each with its agent, status, branch and directory. A pane opens as an editor tab with one live terminal; if another client controls it, the tab is read-only and offers an explicit *Take over*. See [Spaces](/guide/spaces).

<Screenshot src="tabs-dark.png" light="tabs-light.png" alt="An editor tab with a live Claude Code session next to a shell in a split" caption="A pane opens as an editor tab with a live terminal; a tab with several panes shows its split (demo data, follows the site theme)." />

</TabItem>

<TabItem label="Agent status">

Statuses come from the agent hooks that report to `poimen-server`. A blocked agent rings on its tab and sidebar row, a done one counts as unread, and "Next waiting agent" jumps to the next one that needs you. See [Agent board](/guide/agent-board).

<Screenshot src="blocked-dark.png" light="blocked-light.png" alt="A blocked agent: the space card is marked waiting: permission and the terminal shows the question Claude Code asks, with a 1 waiting count in the status bar" caption="A blocked agent is marked on its space card and row; the status bar counts the waiting agents (demo data, follows the site theme)." />

</TabItem>

<TabItem label="Files">

The Project panel shows the files, the changes and the pull request checks of the active space. A pane editor opens the files of a pane beside it, so you can read and edit what the agent works on. See [Files and editor](/guide/files).

<Screenshot src="pane-editor-dark.png" light="pane-editor-light.png" alt="A Claude Code pane with its editor beside it: a file tree with git status letters and an open TypeScript file" caption="An agent's pane with its editor (demo data, follows the site theme)." />

</TabItem>

<TabItem label="Flow">

The Output panel reads the session transcripts of Claude Code, GitHub Copilot CLI and Codex CLI, read-only (Codex CLI subagents are not shown). The **Flow** tab draws a run as a graph: the main agent, its subagents and the skills each one called, with status, duration and tokens per node. See [Subagents and the Flow tab](/guide/agents#subagents-and-the-flow-tab).

<Screenshot src="flow-subagents-dark.png" light="flow-subagents-light.png" alt="The Flow tab with a run of one main agent, subagents for implementing, reviewing and fixing, and the skills implementation and code-review nested under them, each with status, duration, tool calls and tokens" caption="A run with subagents and skills nested under the agent that called them (running nodes are outlined, follows the site theme)." />

</TabItem>

<TabItem label="Review">

The Changes tab shows the diff of an agent's work against the base branch or the uncommitted changes. Comment on lines and send all comments to the agent as one prompt; findings of a review show below their lines. See [Changes and review](/guide/changes).

<Screenshot src="changes-comments-dark.png" light="changes-comments-light.png" alt="The Changes tab with the diff of angular.json, a comment box below line 4 and the Comments panel with one pending comment" caption="A line comment on an agent's change, waiting to be sent (demo data, follows the site theme)." />

</TabItem>

<TabItem label="Board">

The space board shows your spaces as cards in lanes of a status you choose, such as Todo, In progress, In review and Done, with the agents of each space. See [Space board](/guide/board).

<Screenshot src="board-dark.png" light="board-light.png" alt="The space board with the lanes Todo, In progress, In review and Done and one card per space with its branch, machine and agents" caption="Spaces by status on the board (demo data, follows the site theme)." />

</TabItem>

<TabItem label="Console">

`poimen` in any terminal opens the same spaces and agents as a full-screen text UI, over ssh, on a server without a desktop or from a phone; `poimen <command>` steers them from scripts. See [Terminal UI](/guide/tui) and [the CLI](/guide/console#the-cli).

<Video name="console" poster="console-tui-dark.png" light="console-tui-light.png" alt="The poimen TUI with the space demo-api: the sidebar lists the agents api blocked on a permission, docs and tests working, and the three panes show their output" caption="Three demo agents in the TUI: one asks a permission that is answered in its pane (demo agents, follows the site theme until it plays)." />

</TabItem>

</Tabs>

## What else it does

- **[Scheduled scripts](/guide/scripts)**: an agent script runs on a schedule, after you agreed to it once
- **[GitHub Agentic Workflows](/guide/agentic-workflows)**: run them on this computer or on GitHub, and approve what they want to write (experimental)
- **[One task, several repositories](/guide/multi-repo)**: one space with a worktree of each repository on the same branch
- **[Usage limits and budgets](/guide/accounts-and-limits)**: see how much of a limit is used, and let Claude agents pause before they reach it
- **[A board of your spaces](/guide/board)**: every space is a card in the lane you put it in

## Download

<Downloads />

See [Download](/download) for the installers per platform and how to verify them, and the [Code signing policy](/download#code-signing-policy). New here? Read the [installation guide](/guide/installation): no other tool is needed. The macOS app is signed and notarized; the Windows installers are not code-signed yet.

## Learn more

- [Guide](/guide/): a tour of the window, then step by step from the first space to agents that lead other agents
- [Download](/download) per platform, and [installation](/guide/installation)
- [poimen compared](/guide/compare) with Orca, Conductor, herdr and other agent managers
- [Questions and answers](/guide/faq)
- [Changelog](https://github.com/GravionLabs/poimen/blob/main/CHANGELOG.md)
- [Source and issues on GitHub](https://github.com/GravionLabs/poimen)
