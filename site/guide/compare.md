# poimen compared

poimen is one of several tools that run coding agents side by side. This page puts it next to the others, so you can pick the one that fits how you work.

**Checked on 20 December 2026.** Every statement about another tool links to that tool's own docs or repository in the [sources](#sources) at the end. "Unknown" means none of its pages says it, not that the feature is missing. These tools ship fast: follow the source before you rely on a cell, and send corrections as an [issue](https://github.com/GravionLabs/poimen/issues).

<Screenshot src="sidebar-dark.png" light="sidebar-light.png" alt="The poimen window with the Spaces sidebar as cards: poimen working, billing-api waiting for permission, docs done and infra idle, each with its panes and agent status, and two remote machines below" caption="poimen: spaces with their agents, and remote machines below (demo data, follows the site theme)." />

## The tools

Desktop apps with a worktree per task: Orca, Conductor, Emdash, Paradev (formerly Superset) and T3 Code. Terminal-first tools: herdr (here Herdr TUI, a terminal multiplexer with a server), cmux (a macOS terminal for agents) and Claude Squad (a TUI over tmux). poimen is a desktop app and a TUI on one server.

## Platforms, license and price

| Tool | Platforms | License | Price |
| :-- | :-- | :-- | :-- |
| poimen | macOS (Apple Silicon), Windows x64, Linux ([Download](/download)) | MIT | Free |
| [Orca](https://orca.dev) | macOS, Windows, Linux [^orca-readme] | MIT [^orca-readme] | Free [^orca-home] |
| [Conductor](https://www.conductor.build) | macOS [^conductor-home] | Unknown | Free; Pro, Team and Enterprise plans for cloud workspaces [^conductor-harnesses] [^conductor-cloud] |
| [herdr](https://herdr.dev) | macOS (Apple silicon), Linux, Windows [^herdr-home] | Apache-2.0 [^herdr-readme] | Free [^herdr-home] |
| [Emdash Classic](https://emdash.com/classic) (development moved to Emdash 2.0 [^emdash-classic]) | macOS, Windows, Linux [^emdash-readme] | Apache-2.0 [^emdash-readme] | Free [^emdash-classic] |
| [Paradev](https://paradev.com) | macOS; Linux AppImage experimental; no Windows yet [^paradev-readme] | MIT [^paradev-readme] | Free; Pro from $20, Team from $60 per user and month [^paradev-pricing] |
| [cmux](https://cmux.com) | macOS 14+ on Apple silicon [^cmux-home] | GPL-3.0-or-later; its server parts BUSL-1.1 [^cmux-license] | Free; paid plans ($15 to $200 a month) for cloud machines, the iOS app from Pro [^cmux-pricing] |
| [Claude Squad](https://smtg-ai.github.io/claude-squad/) | macOS, Linux, Windows builds; needs tmux [^cs-release] [^cs-readme] | AGPL-3.0 [^cs-readme] | No price stated; open source [^cs-readme] |
| [T3 Code](https://t3.codes) | macOS, Windows, Linux, web [^t3-readme] | MIT [^t3-readme] | Free [^t3-readme] |

## Features

| Tool | Worktree per task | Terminals survive an app restart | Remote machines | Console or TUI | MCP for agents | Agent CLIs | Phone |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| poimen | Yes ([GitHub and tasks](/guide/github)) | Yes, `poimen-server` owns them ([Terminals](/guide/terminals)) | Over ssh, no open port ([Remote machines](/guide/remote-machines)) | TUI and CLI ([TUI](/guide/tui), [CLI](/guide/console#the-cli)) | Yes ([MCP server](/guide/mcp)) | Claude Code, Copilot CLI, Gemini CLI, Codex CLI and opencode report status; any CLI as a harness ([Agents](/guide/agents)) | The TUI over any ssh client ([TUI](/guide/tui#attach-from-a-phone)); a self-hosted relay with pairing ships, the phone app is not published yet ([Phone and relay](/guide/phone)) |
| Orca | Yes [^orca-readme] | Unknown for the desktop; agents keep running on a Remote Orca Server [^orca-ways] | SSH hosts, Remote Orca Server, cloud VM per worktree [^orca-ways] | Orca CLI [^orca-readme] | Its home page lists "MCP, hooks, and skills" beside the CLI [^orca-home] | Any CLI agent [^orca-readme] | iOS and Android app, in beta [^orca-mobile] |
| Conductor | Yes [^conductor-docs] | Unknown | Cloud workspaces (Pro) [^conductor-cloud] | Unknown; Conductor API (Pro) [^conductor-cloud] | Unknown | Claude Code, Codex, Cursor, OpenCode, Muse Code, Antigravity [^conductor-docs] | "coming soon" in the Cloud FAQ [^conductor-cloud] |
| herdr | Unknown | Yes while its server runs; after a server restart the layout returns and supported agents resume [^herdr-readme] [^herdr-session] | SSH machines in one list [^herdr-readme] | Is a TUI; CLI and socket API [^herdr-readme] | Unknown; agents use the CLI and socket API [^herdr-readme] | Claude Code, Codex, Cursor, OpenCode, Grok and others [^herdr-readme] | iPhone, iPad and Android app of the separate Herdr desktop app, not of this terminal one [^herdr-home] |
| Emdash Classic | Yes [^emdash-readme] | Unknown; hooks support resuming sessions [^emdash-readme] | SSH/SFTP [^emdash-readme] | Unknown | Unknown; syncs MCP servers to agents [^emdash-classic] | 35 agent CLIs [^emdash-providers] | Unknown |
| Paradev | Yes [^paradev-readme] | Yes, a background process keeps them [^paradev-readme] | Remote access (Pro), cloud workspaces (every paid plan) [^paradev-readme] [^paradev-pricing] | `paradev` CLI [^paradev-readme] | Yes [^paradev-readme] | Claude Code, Codex, OpenCode, Gemini, Cursor Agent, Amp and any CLI agent [^paradev-readme] | iOS and Android app (Pro) [^paradev-readme] |
| cmux | Unknown | Layout and supported agent sessions are restored; live processes only with `cmux local-tmux` [^cmux-readme] | `cmux ssh`, cloud machines [^cmux-readme] [^cmux-home] | CLI and socket API [^cmux-readme] | "Most" commands are also MCP tools [^cmux-home]; the README names CLI and socket API only [^cmux-readme] | Any terminal agent; Claude Code teams built in [^cmux-readme] | iPhone app in beta (Pro) [^cmux-home] |
| Claude Squad | Yes, an isolated git workspace per task [^cs-readme] | Unknown; agents run in tmux [^cs-readme] | Unknown | Is a TUI [^cs-readme] | Unknown | Claude Code, Codex, Gemini, Aider and any program [^cs-readme] | Unknown |
| T3 Code | Yes, per thread [^t3-readme] | The desktop server stops with its last window; the background service `t3 up` keeps running [^t3-remote] | LAN, Tailscale or T3 Connect [^t3-readme] [^t3-remote] | `t3` CLI [^t3-mcp] | Yes [^t3-mcp] | Claude Code, Codex, OpenCode, Grok Build, Antigravity, Kiro, Pi and ACP agents [^t3-readme] | iOS and Android app [^t3-readme] |

## When another tool fits better

poimen is young and has gaps. Another tool may suit you better when:

- **You want a phone app today.** poimen's relay and pairing ship, and the app's source is in the repository, but no usable build is published: until then you reach your agents through the [TUI over ssh](/guide/tui#attach-from-a-phone), see [Phone and relay](/guide/phone). Orca (beta), Herdr's desktop app, Paradev (Pro) and T3 Code have iOS and Android apps.
- **You work on a Mac with Claude Code only and want cloud sandboxes.** Conductor is a Mac app built for that, with cloud workspaces on its paid plans.
- **You want a cloud VM per task.** Orca, Paradev, Conductor and cmux offer cloud machines; poimen has no cloud machines of its own.
- **You live in the terminal and want no desktop app.** herdr, cmux (macOS) or Claude Squad stay in the terminal. poimen's [TUI](/guide/tui) covers the same terminals and starts a task from an issue, but review, the board and the runs view are in the desktop app.
- **You need a signed Windows installer.** poimen's Windows installers are not code-signed yet, so SmartScreen warns on the first start ([installation](/guide/installation)). The macOS app is signed and notarized.

poimen fits when you want terminals that outlive the app on a server you own, the same agents in a desktop app and a TUI, remote machines without an open port, and agents that lead other agents over [MCP](/guide/mcp).

## Sources

[^orca-readme]: Orca README: <https://github.com/stablyai/orca#readme>
[^orca-home]: Orca home page, "Is it free?": <https://orca.dev>
[^orca-ways]: Orca docs, ways to run: <https://orca.dev/docs/ways-to-run>
[^orca-mobile]: Orca docs, mobile: <https://orca.dev/docs/mobile>
[^conductor-home]: Conductor home page: <https://www.conductor.build>
[^conductor-docs]: Conductor docs, introduction: <https://www.conductor.build/docs/>
[^conductor-harnesses]: Conductor docs, harnesses: <https://www.conductor.build/docs/reference/harnesses>
[^conductor-cloud]: Conductor docs, Cloud FAQ: <https://www.conductor.build/docs/cloud/faq>
[^herdr-readme]: herdr README: <https://github.com/herdrdev/herdr#readme>
[^herdr-home]: herdr home page: <https://herdr.dev>
[^herdr-session]: herdr docs, session state: <https://herdr.dev/docs/session-state/>
[^emdash-readme]: Emdash Classic README: <https://github.com/generalaction/emdash#readme>
[^emdash-classic]: Emdash Classic page: <https://emdash.com/classic>
[^emdash-providers]: Emdash docs, providers: <https://emdash.com/docs/providers>
[^paradev-readme]: Paradev README and its FAQ: <https://github.com/ParadevAI/Paradev#readme>
[^paradev-pricing]: Paradev pricing: <https://paradev.com/pricing>
[^cmux-readme]: cmux README and its FAQ: <https://github.com/manaflow-ai/cmux#readme>
[^cmux-license]: cmux license: <https://github.com/manaflow-ai/cmux/blob/main/LICENSE>
[^cmux-home]: cmux home page and FAQ: <https://cmux.com>
[^cmux-pricing]: cmux pricing: <https://cmux.com/pricing>
[^cs-readme]: Claude Squad README: <https://github.com/smtg-ai/claude-squad#readme>
[^cs-release]: Claude Squad release assets: <https://github.com/smtg-ai/claude-squad/releases/latest>
[^t3-readme]: T3 Code README: <https://github.com/pingdotgg/t3code#readme>
[^t3-remote]: T3 Code docs, remote access: <https://github.com/pingdotgg/t3code/blob/main/docs/user/remote-access.md>
[^t3-mcp]: T3 Code docs, outside agents over MCP: <https://github.com/pingdotgg/t3code/blob/main/docs/user/outside-agents.md>
