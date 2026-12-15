# poimen compared

poimen is the control room for many coding agents: agents lead agents across repositories and machines, and the app and the terminal client share one server.

Orca, Conductor and Superset (now Paradev) give you one agent per worktree, and herdr gives you a terminal multiplexer that knows its agents. poimen also starts an agent per worktree, and it adds the coordination around them: an agent can start, prompt and wait for other agents over MCP, one task can span several repositories, and the terminals belong to a server that keeps running without the window.

This page compares features as of **December 2026**, from the public pages of each tool. A `?` means we could not confirm it, not that the feature is missing. Corrections are welcome as an [issue](https://github.com/GravionLabs/poimen/issues).

## Features

| | poimen | [Orca](https://github.com/stablyai/orca) | [Conductor](https://conductor.build) | [herdr](https://github.com/herdrdev/herdr) | [Superset (Paradev)](https://paradev.com) |
| --- | --- | --- | --- | --- | --- |
| Kind of client | Desktop app and TUI on one server | Desktop app | Desktop app, macOS only | TUI multiplexer (Rust) | Desktop app |
| Worktree per task | Yes, from an issue, a pull request or an agent ([GitHub and tasks](/guide/github)) | Yes | Yes, a workspace with branch, diff, PR, merge and archive | No | Yes |
| Agents lead agents | MCP tools `start_agent`, `prompt_agent`, `wait_any`, recorded lead runs ([MCP server](/guide/mcp)) | ? | ? | CLI and socket API to spawn panes, prompt and wait | ? |
| One task over several repositories | Yes ([multi-repo tasks](/guide/multi-repo)) | ? | ? | ? | ? |
| Terminals outlive the window | Yes, owned by `poimen-server` | ? | ? | Yes, a background server | ? |
| Restore and resume agents | Resume earlier sessions; an ended agent resumes on the next open ([Agents](/guide/agents)) | ? | ? | Restores the layout and resumes agents | ? |
| Agent status | Working, blocked, error, done, idle from hooks ([Agents](/guide/agents)) | Input alerts on the phone | ? | Working, blocked or idle per pane | Live Activity on the phone (Pro) |
| Agent CLIs | Claude Code, Copilot CLI, Gemini CLI and opencode report status; other CLIs as harnesses | Any CLI agent | Claude Code, Codex, Cursor, OpenCode | ? | Any CLI agent |
| Diff review back to the agent | Line comments sent as one prompt, review findings ([Changes](/guide/changes)) | Diff notes sent to the agent | Diff per workspace | ? | Changes pane |
| Pull requests and checks | Create, review and merge; *Fix checks* and *Address review comments* start an agent | Drafts commits and PRs; failing checks and review comments go back to the agent | PR and merge | ? | PR pane with checks and merge |
| Issue trackers | GitHub issues; Azure DevOps pull requests and work items (read-only) | GitHub, Linear | GitHub issues, Linear issues | ? | Automations from Linear, Sentry, GitHub PRs, Slack |
| Usage limits and accounts | Limits with reset time, agents pause at a limit, accounts per provider ([Accounts and limits](/guide/accounts-and-limits)) | Shows usage limits and when they reset | ? | ? | ? |
| Scheduled and scripted agents | Agent scripts and bots on a cron schedule ([Agent scripts](/guide/scripts)); local runs of gh-aw workflows ship with the next release | ? | ? | ? | Automations |
| Remote machines | Over ssh, no open port ([Remote machines](/guide/remote-machines)) | An Orca server, SSH | ? | SSH machines in one list | A relay to your machines |
| Cloud VMs | No | A cloud VM per worktree | ? | ? | Cloud workspaces (paid) |
| Phone | The TUI over any ssh client, notifications through a command or URL; no app yet | iOS and Android apps | ? | No | Phone apps (Pro) |
| Setup scripts and ports per worktree | No (planned); shows the listening ports of each terminal | ? | `conductor.json` setup and run scripts, `$CONDUCTOR_PORT` | ? | ? |
| Checkpoints | No (planned) | ? | Yes, as a private git ref | ? | ? |
| File and page previews | Markdown with Mermaid, images ([Files](/guide/files)) | Images, PDF, Markdown; built-in browser with Design Mode | ? | ? | ? |
| Plugins | ? | ? | ? | Yes, with a marketplace | ? |

## When to pick something else

poimen is young and has gaps. Pick another tool when one of these matters to you:

- **An app on your phone.** poimen has none yet (planned); you reach your agents through the TUI over ssh. Orca and Superset have phone apps.
- **Linear.** poimen does not read Linear. Orca, Conductor and Superset do.
- **Checkpoints, setup scripts or a port per worktree.** Not in poimen yet (planned). Conductor has all three.
- **Cloud VMs.** poimen runs agents on your machines only. Orca and Superset offer cloud workspaces.
- **Signed installers.** The macOS and Windows installers of poimen are not code-signed yet, so the system warns on the first start ([installation](/guide/installation)).
- **A built-in browser for design work.** Orca has one with a Design Mode.
- **A terminal multiplexer only.** If you live in the terminal and want no desktop app or worktrees, herdr is a lean choice with plugins.
