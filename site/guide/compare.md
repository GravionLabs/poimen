# poimen compared

poimen is one of several tools that run coding agents side by side. This page puts it next to the others, so you can pick the one that fits how you work.

**Checked on 22 December 2026.** Every statement about another tool links to that tool's own docs or repository in the [sources](#sources) at the end. "Unknown" means none of its pages says it, not that the feature is missing. These tools ship fast: follow the source before you rely on a cell, and send corrections as an [issue](https://github.com/GravionLabs/poimen/issues).

<Screenshot src="sidebar-dark.png" light="sidebar-light.png" alt="The poimen window with the Spaces sidebar as cards: poimen working, billing-api waiting for permission, docs done and infra idle, each with its panes and agent status, and two remote machines below" caption="poimen: spaces with their agents, and remote machines below (demo data, follows the site theme)." />

## The tools

From the agent vendors: Claude Code with its agent view (a terminal screen for background sessions) and its desktop app (the Code tab of Claude Desktop), the GitHub Copilot app, and Codex (a CLI, and part of the ChatGPT desktop app). Desktop apps with a worktree per task: Orca, Conductor, Emdash, Paradev (formerly Superset) and T3 Code. Terminals that agents run in: Herdr TUI (a terminal multiplexer with a server), the separate Herdr desktop app, cmux (a macOS app, and a TUI for macOS, Linux and Windows) and Claude Squad (a TUI over tmux). poimen is a desktop app and a TUI on one server.

## Platforms, license and price

| Tool | Platforms | License | Price |
| :-- | :-- | :-- | :-- |
| poimen | macOS (Apple Silicon), Windows x64, Linux ([Download](/download)) | MIT | Free |
| [Claude Code agent view](https://code.claude.com/docs/en/agent-view) (research preview) | macOS 13+, Windows 10 1809+, Ubuntu 20.04+ [^cc-setup] | Proprietary, all rights reserved [^cc-license] | Needs a paid Claude plan or an API account [^cc-setup]; Pro is $20 a month [^claude-pricing] |
| [Claude Code desktop](https://code.claude.com/docs/en/desktop) | macOS, Windows, Linux (beta, Ubuntu and Debian) [^cc-desktop] [^cc-linux] | Unknown | A claude.ai subscription or a third-party provider [^cc-linux]; Pro is $20 a month [^claude-pricing] |
| [GitHub Copilot app](https://github.com/github/app) | macOS, Windows, Linux [^gh-readme] | Proprietary, all rights reserved [^gh-readme] | Any Copilot plan, Free included, or your own model key [^gh-readme]; Pro is $10 a month [^gh-plans] |
| [Codex](https://learn.chatgpt.com/docs/codex/cli) | CLI: macOS, Linux, Windows [^cx-cli]; desktop app: macOS, Windows, Linux (preview) [^cx-app] [^cx-linux] | CLI: Apache-2.0 [^cx-readme]; desktop app: unknown | Free, Go $8, Plus $20, Pro from $100 a month [^cx-pricing] |
| [Orca](https://orca.dev) | macOS, Windows, Linux [^orca-readme] | MIT [^orca-readme] | Free [^orca-home] |
| [Conductor](https://www.conductor.build) | macOS [^conductor-docs] | Unknown | Free; Pro, Team and Enterprise plans for cloud workspaces [^conductor-harnesses] [^conductor-cloud] |
| [Herdr TUI](https://herdr.dev/tui) | macOS, Linux, Windows [^herdr-tui] | Apache-2.0 [^herdr-readme] | Free, open source [^herdr-app-home] |
| [Herdr app](https://herdr.dev) | macOS (Apple silicon), Linux, Windows x86_64 [^herdr-app-home] | Apache-2.0 [^herdr-app-home] | Free [^herdr-app-home] |
| [Emdash Classic](https://emdash.com/classic) (development moved to Emdash 2.0 [^emdash-classic]) | macOS, Windows, Linux [^emdash-readme] | Apache-2.0 [^emdash-readme] | Free [^emdash-classic] |
| [Paradev](https://paradev.com) | macOS; Linux AppImage experimental; no Windows yet [^paradev-readme] | MIT [^paradev-readme] | Free; Pro $20, Team $60, Ultra $200 per user and month (Pro and Team cost less billed yearly) [^paradev-pricing] |
| [cmux](https://cmux.com) | App: macOS 14+ on Apple silicon [^cmux-home]; cmux TUI: macOS, Linux, Windows [^cmux-tui] | GPL-3.0-or-later; its server parts BUSL-1.1 [^cmux-license] | Free; paid plans ($15 to $200 a month) for cloud machines, the iOS app from Pro [^cmux-pricing] |
| [Claude Squad](https://smtg-ai.github.io/claude-squad/) | macOS, Linux; Windows builds exist, but an open issue says new sessions fail there [^cs-release] [^cs-windows]; needs tmux [^cs-readme] | AGPL-3.0 [^cs-readme] | No price stated; open source [^cs-readme] |
| [T3 Code](https://t3.codes) | macOS, Windows, Linux, web [^t3-readme] | MIT [^t3-readme] | Free [^t3-readme] |

## Features

| Tool | Worktree per task | Terminals survive an app restart | Remote machines | Console or TUI | MCP for agents | Agent CLIs | Phone |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| poimen | Yes ([GitHub and tasks](/guide/github)) | Yes, `poimen-server` owns them ([Terminals](/guide/terminals)) | Over ssh, no open port ([Remote machines](/guide/remote-machines)) | TUI and CLI ([TUI](/guide/tui), [CLI](/guide/console#the-cli)) | Yes ([MCP server](/guide/mcp)) | Claude Code, Copilot CLI, Gemini CLI, Codex CLI and opencode report status; any CLI as a harness ([Agents](/guide/agents)) | The TUI over any ssh client ([TUI](/guide/tui#attach-from-a-phone)); a self-hosted relay with pairing ships, the phone app is not published yet ([Phone and relay](/guide/phone)) |
| Claude Code agent view | Yes, before a session edits files [^cc-agentview] | Yes, a background service runs the sessions; not over a shutdown [^cc-agentview] | Sessions run on the machine they start on [^cc-agentview] | Is a TUI (`claude agents`) [^cc-agentview] | `claude mcp serve` offers Claude Code's tools, not its sessions [^cc-mcp] | Claude Code [^cc-agentview] | Claude app for iOS and Android through Remote Control [^cc-rc] |
| Claude Code desktop | Yes, turned on per session [^cc-desktop] | Quitting interrupts a local turn, which goes on when you open the session [^cc-desktop]; cloud sessions and SSH tasks can keep running [^cc-desktop] [^cc-ssh] | SSH machines and cloud sessions [^cc-desktop] | The `claude` CLI, a separate surface [^cc-desktop] | Unknown; Claude can list and message your other sessions [^cc-desktop] | Claude Code [^cc-desktop] | Claude app for iOS and Android: cloud sessions and Remote Control [^cc-desktop] [^cc-rc] |
| GitHub Copilot app | Yes, or the current checkout [^gh-sessions] | Cloud sessions run off your machine [^gh-about]; unknown for local ones | SSH hosts, WSL and cloud sandboxes [^gh-sessions] | Copilot CLI, a separate surface the app is built on [^gh-about] | Unknown; it connects to MCP servers [^gh-custom] | GitHub Copilot, with a choice of models and your own provider [^gh-about] | GitHub Mobile, for cloud sessions and `/remote` [^gh-about] [^gh-slash] |
| Codex | Yes, in the desktop app [^cx-worktrees] | Unknown; `codex resume` reopens a saved chat [^cx-cli] | SSH hosts and other computers [^cx-remote]; Codex cloud [^cx-mobile] | Codex CLI [^cx-cli] | No: `codex mcp-server` was removed; Codex connects to MCP servers [^cx-mcp] | Codex [^cx-readme] | ChatGPT mobile app, with cloud or a connected Mac or Windows PC [^cx-mobile] |
| Orca | Yes [^orca-readme] | Yes, a background daemon keeps the terminals; not over a reboot [^orca-restore] | SSH hosts, Remote Orca Server, cloud VM per worktree [^orca-ways] | Orca CLI [^orca-readme] | Its home page lists "MCP, hooks, and skills" beside the CLI [^orca-home] | Any CLI agent [^orca-readme] | iOS and Android app, in beta [^orca-mobile] |
| Conductor | Yes [^conductor-docs] | Since 0.103, agents in local workspaces go on over an update and a restart [^conductor-changelog]; its Cloud FAQ says closing the app ends local sessions [^conductor-cloud] | Cloud workspaces (Pro) [^conductor-cloud] | Unknown; Conductor API (Pro) [^conductor-cloud] | A hosted server for cloud workspaces, in beta [^conductor-mcp] | Claude Code, Codex, Cursor, OpenCode, Muse Code, Antigravity [^conductor-docs] | An iOS app paired with the Mac, for local workspaces [^conductor-remote] |
| Herdr TUI | Yes, `herdr worktree create` [^herdr-docs] | Yes while its server runs; after a server restart the layout returns and supported agents resume [^herdr-readme] [^herdr-session] | SSH machines in one list [^herdr-readme] | Is a TUI; CLI and socket API [^herdr-readme] | Unknown; agents use the CLI and socket API [^herdr-readme] | Claude Code, Codex, Cursor, OpenCode, Grok and others [^herdr-readme] | The TUI over any ssh client [^herdr-docs] |
| Herdr app | Yes, a shipped worktree dialog [^herdr-app-worktree] | Yes, `herdr-core` keeps them; after a reboot panes come back with a shell, and a program that says how to resume it starts again [^herdr-app-readme] | SSH machines [^herdr-app-readme] | `hc` and `herdr-app` commands [^herdr-app-readme] [^herdr-app-home] | Unknown | Any terminal program; status from agents that speak OSC 7501 [^herdr-app-home] | iPhone, iPad and Android app [^herdr-app-home] |
| Emdash Classic | Yes [^emdash-readme] | Optional through tmux, not over a reboot; not for local Windows sessions [^emdash-tmux] | SSH/SFTP [^emdash-readme] | Unknown | Unknown; syncs MCP servers to agents [^emdash-classic] | 35 agent CLIs [^emdash-providers] | Unknown |
| Paradev | Yes [^paradev-readme] | Yes, a background process keeps them [^paradev-readme] | Remote access (Pro), cloud workspaces (every paid plan) [^paradev-readme] [^paradev-pricing] | `paradev` CLI [^paradev-readme] | Yes [^paradev-readme] | Claude Code, Codex, OpenCode, Gemini, Cursor Agent, Amp and any CLI agent [^paradev-readme] | iOS and Android app (Pro) [^paradev-readme] |
| cmux | Unknown | The README says layout and supported agent sessions are restored, live processes only with `cmux local-tmux` [^cmux-readme]; the home page says terminals and agents keep running through a quit [^cmux-home] | `cmux ssh`, cloud machines [^cmux-readme] [^cmux-home] | CLI and socket API [^cmux-readme]; cmux TUI [^cmux-tui] | "Most" commands are also MCP tools [^cmux-home]; the README names CLI and socket API only [^cmux-readme] | Any terminal agent; Claude Code teams built in [^cmux-readme] | iPhone app in beta (Pro) [^cmux-home] |
| Claude Squad | Yes, an isolated git workspace per task [^cs-readme] | Unknown; agents run in tmux [^cs-readme] | Unknown | Is a TUI [^cs-readme] | Unknown | Claude Code, Codex, Gemini, Aider and any program [^cs-readme] | Unknown |
| T3 Code | Yes, per thread [^t3-readme] | The desktop server stops with its last window; the background service `t3 up` keeps running [^t3-remote] | LAN, Tailscale or T3 Connect [^t3-readme] [^t3-remote] | `t3` CLI [^t3-mcp] | Yes [^t3-mcp] | Claude Code, Codex, OpenCode, Grok Build, Antigravity, Kiro, Pi, Muse Code, fx and ACP agents [^t3-readme] | iOS and Android app [^t3-readme] |

## When another tool fits better

poimen is young and has gaps. Another tool may suit you better when:

- **You want a phone app today.** poimen's relay and pairing ship, and the app's source is in the repository, but no usable build is published: until then you reach your agents through the [TUI over ssh](/guide/tui#attach-from-a-phone), see [Phone and relay](/guide/phone). Orca (beta), the Herdr app, Paradev (Pro) and T3 Code have iOS and Android apps, the Claude and ChatGPT apps reach Claude Code and Codex, GitHub Mobile reaches Copilot sessions, and Conductor and cmux (beta, Pro) have iPhone apps.
- **You work on a Mac and want cloud sandboxes.** Conductor is a Mac app with cloud workspaces on its paid plans.
- **You want a cloud VM per task.** Orca, Paradev, Conductor, cmux, Claude Code, the Copilot app and Codex offer cloud machines or cloud sessions; poimen has no cloud machines of its own.
- **You live in the terminal and want no desktop app.** Herdr TUI, cmux TUI, Claude Squad or Claude Code's agent view stay in the terminal. poimen's [TUI](/guide/tui) covers the same terminals and starts a task from an issue, but review, the board and the runs view are in the desktop app.
- **You use one vendor's agent only.** Claude Code's agent view and desktop app, the Copilot app and Codex are that vendor's own tools for its plans.
- **You need a signed Windows installer.** poimen's Windows installers are not code-signed yet, so SmartScreen warns on the first start ([installation](/guide/installation)). The macOS app is signed and notarized.

poimen fits when you want terminals that outlive the app on a server you own, the same agents in a desktop app and a TUI, remote machines without an open port, and agents that lead other agents over [MCP](/guide/mcp).

## Sources

[^cc-setup]: Claude Code docs, setup: <https://code.claude.com/docs/en/setup>
[^cc-license]: Claude Code license: <https://github.com/anthropics/claude-code/blob/main/LICENSE.md>
[^claude-pricing]: Claude pricing: <https://claude.com/pricing>
[^cc-agentview]: Claude Code docs, agent view: <https://code.claude.com/docs/en/agent-view>
[^cc-desktop]: Claude Code docs, desktop application: <https://code.claude.com/docs/en/desktop>
[^cc-linux]: Claude Code docs, Claude Desktop on Linux: <https://code.claude.com/docs/en/desktop-linux>
[^cc-ssh]: Claude Code docs, SSH sessions: <https://code.claude.com/docs/en/desktop-ssh>
[^cc-mcp]: Claude Code docs, MCP: <https://code.claude.com/docs/en/mcp>
[^cc-rc]: Claude Code docs, Remote Control: <https://code.claude.com/docs/en/remote-control>
[^gh-readme]: GitHub Copilot app README: <https://github.com/github/app#readme>
[^gh-plans]: GitHub Copilot plans: <https://github.com/features/copilot/plans>
[^gh-about]: GitHub docs, the Copilot app: <https://docs.github.com/en/copilot/concepts/copilot-surfaces/github-copilot-app>
[^gh-sessions]: GitHub docs, agent sessions: <https://docs.github.com/en/copilot/how-tos/github-copilot-app/agent-sessions>
[^gh-custom]: GitHub docs, customizing the app: <https://docs.github.com/en/copilot/how-tos/github-copilot-app/customize-github-copilot-app>
[^gh-slash]: GitHub docs, slash commands: <https://docs.github.com/en/copilot/reference/github-copilot-app-reference/slash-commands>
[^cx-cli]: Codex CLI docs: <https://learn.chatgpt.com/docs/codex/cli>
[^cx-app]: ChatGPT desktop app docs: <https://learn.chatgpt.com/docs/app>
[^cx-linux]: ChatGPT desktop app for Linux: <https://learn.chatgpt.com/docs/linux/linux-app>
[^cx-readme]: Codex CLI README: <https://github.com/openai/codex#readme>
[^cx-pricing]: Codex pricing: <https://learn.chatgpt.com/docs/pricing>
[^cx-worktrees]: Codex docs, worktrees: <https://learn.chatgpt.com/docs/environments/git-worktrees>
[^cx-remote]: Codex docs, remote connections: <https://learn.chatgpt.com/docs/remote-connections>
[^cx-mobile]: Codex docs, mobile: <https://learn.chatgpt.com/docs/mobile>
[^cx-mcp]: Codex docs, MCP server removal: <https://learn.chatgpt.com/docs/mcp-server>
[^orca-readme]: Orca README: <https://github.com/stablyai/orca#readme>
[^orca-home]: Orca home page, "Is it free?": <https://orca.dev>
[^orca-restore]: Orca docs, session restore: <https://orca.dev/docs/model/session-restore>
[^orca-ways]: Orca docs, ways to run: <https://orca.dev/docs/ways-to-run>
[^orca-mobile]: Orca docs, mobile: <https://orca.dev/docs/mobile>
[^conductor-docs]: Conductor docs, introduction: <https://www.conductor.build/docs/>
[^conductor-harnesses]: Conductor docs, harnesses: <https://www.conductor.build/docs/reference/harnesses>
[^conductor-cloud]: Conductor docs, Cloud FAQ: <https://www.conductor.build/docs/cloud/faq>
[^conductor-changelog]: Conductor changelog: <https://www.conductor.build/changelog>
[^conductor-remote]: Conductor docs, remote control: <https://www.conductor.build/docs/reference/remote-control>
[^conductor-mcp]: Conductor docs, MCP server: <https://www.conductor.build/docs/api/mcp>
[^herdr-readme]: herdr README: <https://github.com/herdrdev/herdr#readme>
[^herdr-tui]: Herdr TUI home page: <https://herdr.dev/tui/>
[^herdr-docs]: Herdr TUI documentation in one file: <https://herdr.dev/llms-full.txt>
[^herdr-app-home]: Herdr app home page and its questions: <https://herdr.dev>
[^herdr-app-readme]: Herdr app README: <https://github.com/herdrdev/herdr-app#readme>
[^herdr-app-worktree]: Herdr app, shipped worktree mod: <https://github.com/herdrdev/herdr-app/tree/master/defaults/mods/worktree>
[^herdr-session]: herdr docs, session state: <https://herdr.dev/tui/docs/session-state/>
[^emdash-readme]: Emdash Classic README: <https://github.com/generalaction/emdash#readme>
[^emdash-classic]: Emdash Classic page: <https://emdash.com/classic>
[^emdash-tmux]: Emdash docs, tmux sessions: <https://emdash.com/docs/tmux-sessions>
[^emdash-providers]: Emdash docs, providers: <https://emdash.com/docs/providers>
[^paradev-readme]: Paradev README and its FAQ: <https://github.com/ParadevAI/Paradev#readme>
[^paradev-pricing]: Paradev pricing: <https://paradev.com/pricing>
[^cmux-readme]: cmux README and its FAQ: <https://github.com/manaflow-ai/cmux#readme>
[^cmux-tui]: cmux docs, TUI: <https://cmux.com/docs/tui>
[^cmux-license]: cmux license: <https://github.com/manaflow-ai/cmux/blob/main/LICENSE>
[^cmux-home]: cmux home page and FAQ: <https://cmux.com>
[^cmux-pricing]: cmux pricing: <https://cmux.com/pricing>
[^cs-readme]: Claude Squad README: <https://github.com/smtg-ai/claude-squad#readme>
[^cs-release]: Claude Squad release assets: <https://github.com/smtg-ai/claude-squad/releases/latest>
[^cs-windows]: Claude Squad issue 275, open: <https://github.com/smtg-ai/claude-squad/issues/275>
[^t3-readme]: T3 Code README: <https://github.com/pingdotgg/t3code#readme>
[^t3-remote]: T3 Code docs, remote access: <https://github.com/pingdotgg/t3code/blob/main/docs/user/remote-access.md>
[^t3-mcp]: T3 Code docs, outside agents over MCP: <https://github.com/pingdotgg/t3code/blob/main/docs/user/outside-agents.md>
