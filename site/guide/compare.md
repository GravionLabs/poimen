# poimen compared

poimen is one of several tools that run coding agents side by side. This page puts it next to the others, so you can pick the one that fits how you work.

**Checked on 25 December 2026.** Every statement about another tool links to that tool's own docs or repository in the [sources](#sources) at the end. "Unknown" means none of its pages says it, not that the feature is missing. These tools ship fast: follow the source before you rely on a cell, and send corrections as an [issue](https://github.com/GravionLabs/poimen/issues).

<Screenshot src="sidebar-dark.png" light="sidebar-light.png" alt="The poimen window with the Spaces sidebar as cards: poimen working, billing-api waiting for permission, docs done and infra idle, each with its panes and agent status, and two remote machines below" caption="poimen: spaces with their agents, and remote machines below (demo data, follows the site theme)." />

## The tools

From the agent vendors: Claude Code with its agent view (a terminal screen for background sessions) and its desktop app (the Code tab of Claude Desktop), the GitHub Copilot app, and Codex (a CLI, and part of the ChatGPT desktop app), and Google Antigravity (desktop, web and mobile apps and a CLI). The agents window of Cursor, whose documentation now runs under the name Grok Build [^grok-overview]. Desktop apps with a worktree per task: Orca, Conductor, Emdash, Paradev (formerly Superset), T3 Code, Paseo (also a CLI, web and mobile) and Orchestrator (the repository is still named Agent Orchestrator). Terminals that agents run in: Herdr TUI (a terminal multiplexer with a server), the separate Herdr desktop app, cmux (a macOS app, and a TUI for macOS, Linux and Windows) and Claude Squad (a TUI over tmux). poimen is a desktop app and a TUI on one server.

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
| [Claude Squad](https://smtg-ai.github.io/claude-squad/) | macOS, Linux; Windows builds exist, but an open issue says new sessions fail there [^cs-release] [^cs-windows]; needs tmux and `gh` [^cs-readme] | AGPL-3.0 [^cs-readme] | No price stated; open source [^cs-readme] |
| [T3 Code](https://t3.codes) | macOS, Windows, Linux, web [^t3-readme] | MIT [^t3-readme] | Free; T3 Connect links up to 3 host machines, more with a paid T3 Chat plan [^t3-readme] [^t3-remote] |
| [Paseo](https://paseo.sh) | macOS, Windows, Linux, iOS, Android, web [^paseo-download] | Apache-2.0 [^paseo-docs] | Free [^paseo-home] |
| [Orchestrator](https://github.com/OrchestratorInc/agent-orchestrator) (Agent Orchestrator) | macOS, Windows, iPhone, Android [^ao-readme]; Linux [^ao-repo] | Apache-2.0 [^ao-faq] | The local app has no price stated, agent usage is billed by your providers; Orchestrator Cloud is paid [^ao-faq] |
| [Grok Build agents window](https://docs.grok.com/build/agents-window/agent/agents-window) (Cursor) | macOS, Windows, Linux [^grok-install]; iOS and Android [^grok-mobile] | Unknown | A free plan with limited usage, and paid plans [^grok-pricing] |
| [Google Antigravity](https://antigravity.google/docs/getting-started) | macOS, Windows, Linux, ChromeOS, Googlebook, Android, iOS, iPadOS [^ag-llms] | Unknown | Free tier, Google AI Pro and Ultra plans, Gemini Enterprise for teams [^ag-llms] |

## Features

| Tool | Worktree per task | Terminals survive an app restart | Remote machines | Console or TUI | MCP for agents | Agent CLIs | Phone |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| poimen | Yes ([GitHub and tasks](/guide/github)) | Yes, `poimen-server` owns them ([Terminals](/guide/terminals)) | Over ssh, no open port ([Remote machines](/guide/remote-machines)) | TUI and CLI ([TUI](/guide/tui), [CLI](/guide/console#the-cli)) | Yes ([MCP server](/guide/mcp)) | Claude Code, Copilot CLI, Gemini CLI, Codex CLI and opencode report status; any CLI as a harness ([Agents](/guide/agents)) | The TUI over any ssh client ([TUI](/guide/tui#attach-from-a-phone)); a self-hosted relay with pairing ships, the phone app is not published yet ([Phone and relay](/guide/phone)) |
| Claude Code agent view | Yes, before a session edits files [^cc-agentview] | Yes, a background service runs the sessions; not over a shutdown [^cc-agentview] | Sessions run on the machine they start on [^cc-agentview] | Is a TUI (`claude agents`) [^cc-agentview] | `claude mcp serve` offers Claude Code's tools, not its sessions [^cc-mcp] | Claude Code [^cc-agentview] | Claude app for iOS and Android through Remote Control, for Claude Code sessions; its background sessions are not mentioned [^cc-rc] |
| Claude Code desktop | Yes, turned on per session [^cc-desktop] | Quitting interrupts a local turn, which goes on when you open the session [^cc-desktop]; cloud sessions and SSH tasks can keep running [^cc-desktop] [^cc-ssh] | SSH machines and cloud sessions [^cc-desktop] | The `claude` CLI, a separate surface [^cc-desktop] | Unknown; Claude can list and message your other sessions [^cc-desktop] | Claude Code [^cc-desktop] | Claude app for iOS and Android: cloud sessions and Remote Control [^cc-desktop] [^cc-rc] |
| GitHub Copilot app | Yes, or the current checkout [^gh-sessions] | Cloud sessions run off your machine [^gh-about]; unknown for local ones | SSH hosts, WSL and cloud sandboxes [^gh-sessions] | Copilot CLI, a separate surface the app is built on [^gh-about] | Unknown; it connects to MCP servers [^gh-custom] | GitHub Copilot, with a choice of models and your own provider [^gh-about] | GitHub Mobile, for cloud sessions and `/remote` [^gh-about] [^gh-slash] |
| Codex | Yes, in the desktop app [^cx-worktrees] | Unknown; `codex resume` reopens a saved chat [^cx-cli] | SSH hosts and other computers [^cx-remote]; Codex cloud [^cx-mobile] | Codex CLI [^cx-cli] | No: `codex mcp-server` was removed; Codex connects to MCP servers [^cx-mcp] | Codex [^cx-readme] | ChatGPT mobile app, with cloud or a connected Mac or Windows PC [^cx-mobile] |
| Orca | Yes [^orca-readme] | Yes, a background daemon keeps the terminals; not over a reboot [^orca-restore] | SSH hosts, Remote Orca Server, cloud VM per worktree [^orca-ways] | Orca CLI [^orca-readme] | Its home page lists "MCP, hooks, and skills" beside the CLI [^orca-home] | Any CLI agent [^orca-readme] | iOS and Android app, in beta [^orca-mobile] |
| Conductor | Yes [^conductor-docs] | Since 0.103, agents in local workspaces go on over an update and a restart [^conductor-changelog]; its Cloud FAQ says closing the app ends local sessions [^conductor-cloud] | Cloud workspaces (Pro) [^conductor-cloud] | Unknown; Conductor API (Pro) [^conductor-cloud] | A hosted server for cloud workspaces, in beta [^conductor-mcp] | Claude Code, Codex, Cursor, OpenCode, Muse Code, Antigravity [^conductor-docs] | An iOS app paired with the Mac, for local workspaces [^conductor-remote] |
| Herdr TUI | Yes, `herdr worktree create` [^herdr-docs] | Yes while its server runs; after a server restart the layout returns and supported agents resume [^herdr-readme] [^herdr-session] | SSH machines in one list [^herdr-readme] | Is a TUI; CLI and socket API [^herdr-readme] | Unknown; agents use the CLI and socket API [^herdr-readme] | Claude Code, Codex, Cursor, OpenCode, Grok and others [^herdr-readme] | The TUI over any ssh client [^herdr-docs] |
| Herdr app | Yes, a shipped worktree dialog [^herdr-app-worktree] | Yes, `herdr-core` keeps them; after a reboot panes come back with a shell, and only a program that says how to resume it (pi does) starts again [^herdr-app-readme] [^herdr-app-home] | SSH machines [^herdr-app-readme] | `hc` and `herdr-app` commands [^herdr-app-readme] [^herdr-app-home] | Unknown | Any terminal program; status from agents that speak OSC 7501 [^herdr-app-home] | iPhone, iPad and Android app [^herdr-app-home] |
| Emdash Classic | Yes [^emdash-readme] | Optional through tmux, not over a reboot; not for local Windows sessions [^emdash-tmux] | SSH/SFTP [^emdash-readme] | Unknown | Unknown; syncs MCP servers to agents [^emdash-classic] | 35 agent CLIs [^emdash-providers] | Unknown |
| Paradev | Yes [^paradev-readme] | Yes, a background process keeps them [^paradev-readme] | Remote access (Pro), cloud workspaces (every paid plan) [^paradev-readme] [^paradev-pricing] | `paradev` CLI [^paradev-readme] | Yes [^paradev-readme] | Claude Code, Codex, OpenCode, Gemini, Cursor Agent, Amp and any CLI agent [^paradev-readme] | iOS and Android app (Pro) [^paradev-readme] |
| cmux | Unknown | The README says layout and supported agent sessions are restored, live processes only with `cmux local-tmux` [^cmux-readme]; the home page says terminals and agents keep running through a quit [^cmux-home] | `cmux ssh`, cloud machines [^cmux-readme] [^cmux-home] | CLI and socket API [^cmux-readme]; cmux TUI [^cmux-tui] | "Most" commands are also MCP tools [^cmux-home]; the README names CLI and socket API only [^cmux-readme] | Any terminal agent; Claude Code teams built in [^cmux-readme] | iPhone app in beta (Pro) [^cmux-home] |
| Claude Squad | Yes, an isolated git workspace per task [^cs-readme] | Unknown; agents run in tmux [^cs-readme] | Unknown | Is a TUI [^cs-readme] | Unknown | Claude Code, Codex, Gemini, Aider and any program [^cs-readme] | Unknown |
| T3 Code | Yes, per thread [^t3-readme] | The desktop server stops with its last window; the background service `t3 up` keeps running [^t3-remote] | LAN, Tailscale or T3 Connect [^t3-readme] [^t3-remote] | `t3` CLI [^t3-mcp] | Yes [^t3-mcp] | Claude Code, Codex, OpenCode, Grok Build, Antigravity, Kiro, Pi, Muse Code, fx, GitHub Copilot and ACP agents [^t3-readme] | iOS and Android app [^t3-readme] |
| Paseo | Yes [^paseo-readme] | Running terminals survive a restart of its daemon by default [^paseo-daemon] | Several machines, SSH hosts [^paseo-readme] [^paseo-hosts] | CLI [^paseo-readme] | Yes, an MCP server [^paseo-mcp] | Claude Code, Codex, Copilot, OpenCode, Pi, Antigravity, Mistral Vibe, Muse Code and others [^paseo-readme] | iOS and Android app [^paseo-readme] |
| Orchestrator | Yes [^ao-readme] | Closing the window leaves it running [^ao-status]; chat turns go on over a restart of the daemon or app [^ao-architecture] | Your own Linux VM (experimental) and hosted cloud workspaces [^ao-readme] | `ao` CLI [^ao-readme] | Yes, `ao mcp` [^ao-setup] | Adapters for 45 agents [^ao-readme] | iPhone and Android app [^ao-readme] |
| Grok Build agents window | Yes [^grok-worktrees] | Unknown | Cloud and remote SSH hosts [^grok-window] | A Terminal UI (`grok`) [^grok-overview] | Unknown | Its own agent, with models of several vendors [^grok-pricing] | A native mobile app [^grok-mobile] |
| Google Antigravity | Yes, "New worktree" mode [^ag-projects] | With `agy server`, work goes on after you detach the CLI [^ag-agentview]; over an app restart unknown | SSH hosts [^ag-ssh] | A terminal CLI [^ag-llms] | Unknown | Its own agent [^ag-llms] | Android, iOS and iPadOS apps [^ag-llms] |

## Isolation, sign-in, data and limits

| Tool | Agent sandbox (besides the worktree) | Account or sign-in | Telemetry | Usage limits: shown; start held back; pause and resume | Several repositories in one task |
| :-- | :-- | :-- | :-- | :-- | :-- |
| poimen | **Experimental** profiles `worktree` and `offline`, off by default; Linux and macOS (untested), not on native Windows ([Agent sandbox](/guide/sandbox)) | No poimen account; agents use their own logins, the GitHub views your `gh` login ([Getting started](/guide/getting-started)) | None: poimen sends no usage data or crash reports ([source](https://github.com/GravionLabs/poimen)) | Shown. Near a limit, starts by agents and schedules are refused and yours ask first. Optional pause and resume for Claude agents ([Accounts and limits](/guide/accounts-and-limits)) | Yes, a worktree per repository in one space ([Multi-repo tasks](/guide/multi-repo)) |
| Claude Code agent view | An OS sandbox for shell commands, off by default [^cc-sandbox] | A paid Claude plan, Console account or third-party provider [^cc-setup] | Opt-out on the Claude API; off by default on Bedrock, Vertex and Foundry [^cc-data] | Shown [^cc-costs]; start held back: unknown; an open session goes on after the reset, a background session: unknown [^cc-interactive] | Extra directories with `--add-dir` [^cc-agentview] |
| Claude Code desktop | Cloud sessions run in virtual machines [^cc-data]; local: unknown | A claude.ai subscription, SSO, an API key or a third-party provider [^cc-linux] | Unknown | Shown [^cc-desktop]; start held back: unknown; auto-continue after the reset [^cc-errors] | Added folders (no worktree for them); several repositories in cloud sessions [^cc-desktop] |
| GitHub Copilot app | A local sandbox, off by default [^gh-local-sandbox], and cloud sandboxes [^gh-sessions] [^gh-sandboxes] | A Copilot plan, or your own model key without one [^gh-readme] | Usage data is collected; opt-out unknown [^gh-readme] | Shown [^gh-slash]; start held back: unknown; resumes after a temporary rate limit [^gh-changelog] | Yes, projects (preview) and cloud sandboxes [^gh-projects] [^gh-sandboxes] |
| Codex | An OS sandbox, applied by default [^cx-sandbox] | ChatGPT sign-in or an API key [^cx-auth] | Opt-out for its anonymous usage metrics [^cx-config] | Shown [^cx-slash]; start held back: unknown; pause and resume: unknown | Several folders per project; worktree and pull request actions on the primary one only [^cx-projects] |
| Orca | None built in (a worktree is no sandbox); an optional cloud VM per worktree [^orca-agents] [^orca-ways] | Your agents' accounts [^orca-llms]; an Orca account: unknown | Opt-out [^orca-telemetry] | Shown [^orca-usage]; start held back: unknown; Claude and Codex chats continue after the reset [^orca-chat] | Yes [^orca-multirepo] |
| Conductor | None locally [^conductor-faq]; Linux sandboxes in the cloud [^conductor-security] | GitHub and at least one agent provider [^conductor-install] | Analytics are collected; an off switch: unknown [^conductor-privacy] | Shown for some agents [^conductor-antigravity]; start held back: unknown; resumes a chat after the reset [^conductor-changelog] | Yes, in local workspaces [^conductor-changelog] |
| Herdr TUI | Unknown | Unknown | Unknown | Unknown | Unknown |
| Herdr app | Unknown | No account [^herdr-app-home] | Opt-out [^herdr-app-readme] | Unknown | Unknown |
| Emdash Classic | Unknown | None for local use [^emdash-install] | Opt-out [^emdash-telemetry] | Shown for Claude Code and Codex [^emdash-changelog]; start held back: unknown; pause and resume: unknown | Unknown |
| Paradev | None locally; cloud workspaces run in a cloud sandbox [^paradev-faq] [^paradev-cloud] | Your agents' accounts [^paradev-pricing]; a Paradev account for the phone app [^paradev-mobile] | Opt-out [^paradev-telemetry] | Shown [^paradev-usage]; a launch skips a login that is at its limit [^paradev-usage]; pause and resume: unknown, you can switch the account [^paradev-usage] | Yes, in cloud workspaces; local: unknown [^paradev-workspaces] |
| cmux | Cloud machines are microVMs [^cmux-security]; local: unknown | Your agents' keys [^cmux-pricing]; a cmux account for the iOS app [^cmux-ios] | Opt-out [^cmux-config] | Unknown | Unknown |
| Claude Squad | Unknown | Unknown | Unknown | Unknown | Unknown |
| T3 Code | None of its own stated; permission modes, "Full access" by default [^t3-permissions] | A signed-in agent; a T3 account only for T3 Connect [^t3-readme] [^t3-background] | Opt-out ("Minimal" by default) [^t3-telemetry] | Shown [^t3-usage]; start held back: unknown; "Resume at reset" [^t3-sidebar] | Yes [^t3-multirepo] |
| Paseo | None by default: agents run as the daemon's user [^paseo-security] | No Paseo account [^paseo-docs] | None [^paseo-docs] | Shown [^paseo-cli]; start held back: unknown; pause and resume: unknown | Unknown |
| Orchestrator | Cloud sessions run in hosted sandboxes [^ao-platforms]; local: unknown | Your agent and GitHub sign-ins [^ao-readme]; an account for Cloud and for your own remote hosts [^ao-setup] [^ao-readme] | Opt-out [^ao-telemetry] | Shown [^ao-dashboard]; start held back: unknown; pause and resume: unknown | Yes, workspace projects [^ao-projects] |
| Grok Build agents window | Shell commands are sandboxed when possible [^grok-runmodes] | A Grok Build account [^grok-install] | Unknown | Shown [^grok-pricing]; start held back: unknown; pause and resume: unknown | Yes, for cloud agents [^grok-cloud] |
| Google Antigravity | A terminal sandbox, on by default [^ag-sandbox] | A Google account [^ag-install] | A switch, "Enable Telemetry"; its default: unknown [^ag-settings] | Shown [^ag-usage]; start held back: unknown; pause and resume: unknown | Yes, a project with several folders [^ag-projects] |

## When another tool fits better

poimen is young and has gaps. Another tool may suit you better when:

- **You want a phone app today.** poimen's relay and pairing ship, and the app's source is in the repository, but no usable build is published: until then you reach your agents through the [TUI over ssh](/guide/tui#attach-from-a-phone), see [Phone and relay](/guide/phone). Orca (beta), the Herdr app, Paradev (Pro), T3 Code, Paseo, Orchestrator, the Grok Build agents window and Antigravity have mobile apps, the Claude and ChatGPT apps reach Claude Code and Codex, GitHub Mobile reaches Copilot sessions, and Conductor and cmux (beta, Pro) have iPhone apps.
- **You work on a Mac and want cloud sandboxes.** Conductor is a Mac app with cloud workspaces on its paid plans.
- **You want a cloud VM per task.** Orca, Paradev, Conductor, cmux, Claude Code, the Copilot app, Codex, Orchestrator and the Grok Build agents window offer cloud machines or cloud sessions; poimen has no cloud machines of its own.
- **You live in the terminal and want no desktop app.** Herdr TUI, cmux TUI, Claude Squad or Claude Code's agent view stay in the terminal. poimen's [TUI](/guide/tui) covers the same terminals and starts a task from an issue, but review, the board and the runs view are in the desktop app.
- **You use one vendor's agent only.** Claude Code's agent view and desktop app, the Copilot app, Codex and Antigravity are that vendor's own tools for its plans.
- **You want to dictate your prompts.** poimen has no voice input. Claude Code's agent view [^cc-voice], the Copilot app [^gh-sessions], the Codex desktop app [^cx-prompting], Orca [^orca-mobile], Conductor on recent Apple silicon Macs [^conductor-changelog], Paseo [^paseo-voice], Orchestrator [^ao-status], the Grok Build agents window [^grok-prompting], Antigravity [^ag-voice], T3 Code [^t3-voice], and the phone apps of the Herdr app [^herdr-mobile], Paradev [^paradev-mobile] and cmux [^cmux-privacy] take dictation.
- **Your repositories are on GitLab.** poimen's issue and pull request views work with GitHub and, read-only, [Azure DevOps](/guide/github#azure-devops-pull-requests), but not GitLab. Orca [^orca-gitlab], Emdash [^emdash-changelog], Paseo [^paseo-forges], Orchestrator [^ao-docs], T3 Code [^t3-source], Paradev (a plugin, GitLab.com only) [^paradev-gitlab], the Grok Build agents window (paid GitLab plans) [^grok-gitlab] and Codex's cloud code review (beta) [^cx-gitlab] work with GitLab.
- **You want system notifications.** poimen [sends none for agents](/guide/agents#attention). Claude Code desktop [^cc-desktop], the Copilot app [^gh-changelog], Codex [^cx-notifications], Orca [^orca-notifications], the Herdr TUI [^herdr-docs], the Herdr app [^herdr-app-commands], Emdash [^emdash-changelog], Paradev [^paradev-readme], cmux [^cmux-readme], Paseo [^paseo-notifications], Orchestrator [^ao-telemetry], the Antigravity app [^ag-settings] and Antigravity's CLI (off by default) [^ag-agentview] send them.
- **You want more than the status of Codex sessions.** For Codex, poimen shows the status but no transcript, subagents, token totals or list of earlier sessions. Codex itself [^cx-cli], Paradev [^paradev-sessions] and cmux [^cmux-vault] read or reopen Codex sessions, Orca [^orca-history] and Emdash [^emdash-providers] resume them, Orchestrator imports them [^ao-import] and T3 Code counts their usage [^t3-usage].
- **You want to search past sessions.** poimen lists the earlier Claude Code, Copilot CLI and Codex CLI sessions of a directory but does not search them. Claude Code's agent view [^cc-agentview], the Copilot app [^gh-slash], Codex [^cx-commands], Orca [^orca-history], Orchestrator [^ao-setup], cmux [^cmux-vault], T3 Code [^t3-sidebar], Antigravity [^ag-search] and the Grok Build agents window [^grok-search] search them.
- **You want to see what a session costs.** poimen shows tokens and limits, no money. Claude Code's `/usage` [^cc-costs], Orca [^orca-usage], Conductor [^conductor-changelog], Paradev [^paradev-usage], Paseo (`paseo agent inspect`) [^paseo-cli], cmux (for Claude Code, off by default) [^cmux-config], T3 Code [^t3-usage], Orchestrator (when the provider reports it) [^ao-faq] and Antigravity's CLI (as data for a status line) [^ag-statusline] show a cost or an estimate, some per session and some per day or period.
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
[^cc-sandbox]: Claude Code docs, sandboxing: <https://code.claude.com/docs/en/sandboxing>
[^cc-data]: Claude Code docs, data usage: <https://code.claude.com/docs/en/data-usage>
[^cc-costs]: Claude Code docs, costs: <https://code.claude.com/docs/en/costs>
[^cc-interactive]: Claude Code docs, interactive mode: <https://code.claude.com/docs/en/interactive-mode>
[^cc-errors]: Claude Code docs, error reference: <https://code.claude.com/docs/en/errors>
[^cc-voice]: Claude Code docs, voice dictation: <https://code.claude.com/docs/en/voice-dictation>
[^gh-sandboxes]: GitHub docs, cloud sandboxes: <https://docs.github.com/en/copilot/concepts/security-governance-and-network-settings/about-cloud-sandboxes>
[^gh-local-sandbox]: GitHub docs, cloud and local sandboxes: <https://docs.github.com/en/copilot/concepts/security-governance-and-network-settings/about-cloud-and-local-sandboxes>
[^gh-projects]: GitHub docs, projects in the app: <https://docs.github.com/en/copilot/how-tos/github-copilot-app/working-with-projects>
[^gh-changelog]: GitHub Copilot app changelog: <https://github.com/github/app/blob/main/changelog.md>
[^cx-sandbox]: Codex docs, sandboxing: <https://learn.chatgpt.com/docs/sandboxing>
[^cx-auth]: Codex docs, authentication: <https://learn.chatgpt.com/docs/auth>
[^cx-config]: Codex docs, advanced configuration: <https://learn.chatgpt.com/docs/config-file/config-advanced>
[^cx-slash]: Codex docs, slash commands: <https://learn.chatgpt.com/docs/reference/slash-commands>
[^cx-projects]: Codex docs, projects: <https://learn.chatgpt.com/docs/projects>
[^cx-prompting]: Codex docs, prompting: <https://learn.chatgpt.com/docs/prompting>
[^cx-gitlab]: Codex docs, GitLab: <https://learn.chatgpt.com/docs/third-party/gitlab>
[^cx-notifications]: Codex docs, notifications: <https://learn.chatgpt.com/docs/notifications>
[^cx-commands]: Codex docs, commands: <https://learn.chatgpt.com/docs/reference/commands>
[^orca-agents]: Orca docs, supported agents: <https://orca.dev/docs/agents/supported>
[^orca-llms]: Orca, summary for language models: <https://orca.dev/llms.txt>
[^orca-telemetry]: Orca docs, telemetry: <https://orca.dev/docs/telemetry>
[^orca-usage]: Orca docs, usage tracking: <https://orca.dev/docs/agents/usage-tracking>
[^orca-chat]: Orca docs, native chat: <https://orca.dev/docs/agents/native-chat>
[^orca-multirepo]: Orca docs, multi-repo projects: <https://orca.dev/docs/model/multi-repo-projects>
[^orca-gitlab]: Orca docs, GitHub and GitLab review: <https://orca.dev/docs/review/github>
[^orca-notifications]: Orca docs, notifications: <https://orca.dev/docs/notifications>
[^orca-history]: Orca docs, session history: <https://orca.dev/docs/agents/session-history>
[^conductor-faq]: Conductor docs, FAQ: <https://www.conductor.build/docs/faq>
[^conductor-security]: Conductor docs, security and permissions: <https://www.conductor.build/docs/reference/security-and-permissions>
[^conductor-install]: Conductor docs, installation: <https://www.conductor.build/docs/installation>
[^conductor-privacy]: Conductor docs, privacy: <https://www.conductor.build/docs/reference/privacy>
[^conductor-antigravity]: Conductor docs, Antigravity harness: <https://www.conductor.build/docs/reference/harnesses/antigravity>
[^herdr-mobile]: Herdr mobile apps: <https://herdr.dev/mobile>
[^herdr-app-commands]: Herdr app, commands: <https://github.com/herdrdev/herdr-app/blob/master/docs/commands.md>
[^emdash-install]: Emdash docs, installation: <https://emdash.com/docs/installation>
[^emdash-telemetry]: Emdash docs, telemetry: <https://emdash.com/docs/telemetry>
[^emdash-changelog]: Emdash changelog: <https://emdash.com/changelog>
[^paradev-faq]: Paradev docs, FAQ: <https://github.com/ParadevAI/Paradev/blob/main/apps/docs/content/docs/faq.mdx>
[^paradev-cloud]: Paradev docs, cloud workspaces: <https://github.com/ParadevAI/Paradev/blob/main/apps/docs/content/docs/cloud-workspaces.mdx>
[^paradev-mobile]: Paradev docs, mobile: <https://github.com/ParadevAI/Paradev/blob/main/apps/docs/content/docs/mobile.mdx>
[^paradev-telemetry]: Paradev source, telemetry setting: <https://github.com/ParadevAI/Paradev/blob/main/packages/agent-setup/src/telemetry.ts>
[^paradev-usage]: Paradev docs, usage: <https://github.com/ParadevAI/Paradev/blob/main/apps/docs/content/docs/usage.mdx>
[^paradev-workspaces]: Paradev docs, workspaces: <https://github.com/ParadevAI/Paradev/blob/main/apps/docs/content/docs/workspaces.mdx>
[^paradev-gitlab]: Paradev docs, GitLab plugin: <https://github.com/ParadevAI/Paradev/blob/main/apps/docs/content/docs/plugins/available/gitlab.mdx>
[^paradev-sessions]: Paradev docs, agent sessions: <https://github.com/ParadevAI/Paradev/blob/main/apps/docs/content/docs/agent-sessions.mdx>
[^cmux-security]: cmux docs, cloud security: <https://cmux.com/docs/cloud-security>
[^cmux-ios]: cmux docs, iOS: <https://cmux.com/docs/ios>
[^cmux-config]: cmux docs, configuration: <https://cmux.com/docs/configuration>
[^cmux-privacy]: cmux privacy policy: <https://cmux.com/privacy-policy>
[^cmux-vault]: cmux docs, vault: <https://cmux.com/docs/vault>
[^t3-permissions]: T3 Code docs, permission modes: <https://github.com/pingdotgg/t3code/blob/main/docs/user/permission-modes.md>
[^t3-background]: T3 Code docs, background service: <https://github.com/pingdotgg/t3code/blob/main/docs/user/background-service.md>
[^t3-telemetry]: T3 Code docs, telemetry: <https://github.com/pingdotgg/t3code/blob/main/docs/user/telemetry.md>
[^t3-usage]: T3 Code docs, usage: <https://github.com/pingdotgg/t3code/blob/main/docs/user/usage.md>
[^t3-sidebar]: T3 Code docs, thread sidebar: <https://github.com/pingdotgg/t3code/blob/main/docs/user/thread-sidebar.md>
[^t3-multirepo]: T3 Code docs, multi-repo projects: <https://github.com/pingdotgg/t3code/blob/main/docs/user/multi-repo-projects.md>
[^t3-voice]: T3 Code docs, voice input: <https://github.com/pingdotgg/t3code/blob/main/docs/user/voice-input.md>
[^t3-source]: T3 Code docs, source control: <https://github.com/pingdotgg/t3code/blob/main/docs/user/source-control.md>
[^paseo-download]: Paseo download page: <https://paseo.sh/download>
[^paseo-home]: Paseo home page and FAQ: <https://paseo.sh>
[^paseo-readme]: Paseo README: <https://github.com/getpaseo/paseo#readme>
[^paseo-docs]: Paseo docs, introduction: <https://github.com/getpaseo/paseo/blob/main/public-docs/index.md>
[^paseo-daemon]: Paseo docs, running the daemon: <https://github.com/getpaseo/paseo/blob/main/public-docs/server/running-the-daemon.md>
[^paseo-hosts]: Paseo docs, connected hosts: <https://github.com/getpaseo/paseo/blob/main/public-docs/server/connected-hosts.md>
[^paseo-mcp]: Paseo docs, MCP server: <https://github.com/getpaseo/paseo/blob/main/public-docs/mcp.md>
[^paseo-security]: Paseo docs, security: <https://github.com/getpaseo/paseo/blob/main/public-docs/security/index.md>
[^paseo-cli]: Paseo docs, CLI reference: <https://github.com/getpaseo/paseo/blob/main/public-docs/reference/cli.md>
[^paseo-voice]: Paseo docs, voice: <https://github.com/getpaseo/paseo/blob/main/public-docs/voice.md>
[^paseo-forges]: Paseo, forge providers: <https://github.com/getpaseo/paseo/blob/main/docs/forge-providers.md>
[^paseo-notifications]: Paseo, notifications: <https://github.com/getpaseo/paseo/blob/main/docs/notifications.md>
[^ao-repo]: Agent Orchestrator repository description: <https://github.com/OrchestratorInc/agent-orchestrator>
[^ao-readme]: Agent Orchestrator README: <https://github.com/OrchestratorInc/agent-orchestrator/blob/main/README.md>
[^ao-faq]: Orchestrator docs, FAQ: <https://github.com/OrchestratorInc/agent-orchestrator/blob/main/frontend/src/docs/content/faq.mdx>
[^ao-architecture]: Agent Orchestrator, architecture: <https://github.com/OrchestratorInc/agent-orchestrator/blob/main/docs/architecture.md>
[^ao-setup]: Orchestrator docs, agent setup: <https://github.com/OrchestratorInc/agent-orchestrator/blob/main/frontend/src/docs/content/agent-setup.mdx>
[^ao-platforms]: Orchestrator docs, platforms: <https://github.com/OrchestratorInc/agent-orchestrator/blob/main/frontend/src/docs/content/platforms.mdx>
[^ao-docs]: Orchestrator docs, introduction: <https://github.com/OrchestratorInc/agent-orchestrator/blob/main/frontend/src/docs/content/index.mdx>
[^ao-telemetry]: Agent Orchestrator, telemetry: <https://github.com/OrchestratorInc/agent-orchestrator/blob/main/docs/telemetry.md>
[^ao-dashboard]: Orchestrator docs, dashboard: <https://github.com/OrchestratorInc/agent-orchestrator/blob/main/frontend/src/docs/content/dashboard.mdx>
[^ao-projects]: Orchestrator docs, projects: <https://github.com/OrchestratorInc/agent-orchestrator/blob/main/frontend/src/docs/content/configuration/projects.mdx>
[^ao-status]: Agent Orchestrator, status of its features: <https://github.com/OrchestratorInc/agent-orchestrator/blob/main/docs/STATUS.md>
[^ao-import]: Orchestrator docs, import sessions: <https://github.com/OrchestratorInc/agent-orchestrator/blob/main/frontend/src/docs/content/guides/import-sessions.mdx>
[^grok-overview]: Grok Build docs, Agents Window overview: <https://docs.grok.com/build>
[^grok-window]: Grok Build docs, the Agents Window: <https://docs.grok.com/build/agents-window/agent/agents-window>
[^grok-install]: Grok Build docs, installation: <https://docs.grok.com/build/agents-window/help/getting-started/install>
[^grok-mobile]: Grok Build docs, mobile: <https://docs.grok.com/build/agents-window/cloud-agent/mobile>
[^grok-pricing]: Grok Build docs, models and pricing: <https://docs.grok.com/build/agents-window/models-and-pricing>
[^grok-worktrees]: Grok Build docs, worktrees: <https://docs.grok.com/build/agents-window/configuration/worktrees>
[^grok-runmodes]: Grok Build docs, run modes: <https://docs.grok.com/build/agents-window/agent/security/run-modes>
[^grok-cloud]: Grok Build docs, cloud agents: <https://docs.grok.com/build/agents-window/cloud-agent>
[^grok-prompting]: Grok Build docs, prompting: <https://docs.grok.com/build/agents-window/agent/prompting>
[^grok-gitlab]: Grok Build docs, GitLab: <https://docs.grok.com/build/agents-window/integrations/gitlab>
[^grok-search]: Grok Build docs, conversation search: <https://docs.grok.com/build/agents-window/help/ai-features/conversation-search>
[^ag-llms]: Google Antigravity documentation index: <https://antigravity.google/llms.txt>
[^ag-projects]: Antigravity docs, projects: <https://antigravity.google/docs/projects>
[^ag-agentview]: Antigravity docs, CLI agent view: <https://antigravity.google/docs/cli/agent-view>
[^ag-ssh]: Antigravity docs, SSH: <https://antigravity.google/docs/ssh>
[^ag-sandbox]: Antigravity docs, terminal sandbox: <https://antigravity.google/docs/sandbox>
[^ag-install]: Antigravity docs, installation and sign-in: <https://antigravity.google/docs/install>
[^ag-settings]: Antigravity docs, settings: <https://antigravity.google/docs/settings>
[^ag-usage]: Antigravity docs, /usage: <https://antigravity.google/docs/cli/commands/usage>
[^ag-voice]: Antigravity docs, /voice: <https://antigravity.google/docs/cli/commands/voice>
[^ag-search]: Antigravity docs, search: <https://antigravity.google/docs/search>
[^ag-statusline]: Antigravity docs, status line: <https://antigravity.google/docs/cli/statusline>
