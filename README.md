<h1 align="center">poimen</h1>

<p align="center">
  <b>One window for all your AI coding agents.</b><br>
  Run Claude Code, Copilot CLI and friends side by side, see who needs you, review their work, and never lose a terminal.
</p>

<p align="center">
  <a href="https://gravionlabs.github.io/poimen/download">Download</a> ·
  <a href="https://gravionlabs.github.io/poimen/guide/">Guide</a> ·
  <a href="https://gravionlabs.github.io/poimen/guide/compare">Compare</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

<p align="center">
  <a href="https://gravionlabs.github.io/poimen/">
    <img alt="The poimen app: spaces in the sidebar, agents in tabs, their status at a glance" src="https://gravionlabs.github.io/poimen/videos/app-tour.gif" width="900">
  </a>
</p>

## Why poimen

- **Terminals survive** — close the app, update it, let it crash: your agents keep running and you reattach.
- **Remote machines** — spaces and agents of another computer next to yours, over SSH, no open port.
- **One server, two clients** — the desktop app and the `poimen` console see the same terminals.
- **Agents lead agents** — an MCP server lets an agent start, watch and prompt others, with grants and usage-limit pauses.
- **Any harness** — Claude Code, GitHub Copilot CLI, Gemini CLI, Codex CLI, opencode or your own command.
- **Review like a PR** — diff, line comments back to the agent, commit and push; GitHub and Azure DevOps views.

## What else it does

- **[Scheduled scripts](https://gravionlabs.github.io/poimen/guide/scripts)** — an agent script runs on a schedule, after you agreed to it once.
- **[GitHub Agentic Workflows](https://gravionlabs.github.io/poimen/guide/agentic-workflows)** — run them on this computer or on GitHub, and approve what they want to write (experimental).
- **[One task, several repositories](https://gravionlabs.github.io/poimen/guide/multi-repo)** — one space with a worktree of each repository on the same branch.
- **[Usage limits and budgets](https://gravionlabs.github.io/poimen/guide/accounts-and-limits)** — see how much of a limit is used, and let Claude agents pause before they reach it.
- **[A board of your spaces](https://gravionlabs.github.io/poimen/guide/board)** — every space is a card in the lane you put it in.

## Install

| System | How |
|---|---|
| macOS (Apple Silicon) | `.dmg` from the [download page](https://gravionlabs.github.io/poimen/download) |
| Windows x64 | `-setup.exe` or `.msi` |
| Debian, Ubuntu | `.deb` |
| Fedora, openSUSE | `.rpm` |
| Any Linux | `.AppImage` |

Nothing else to install: the server ships inside.
First steps: [Getting started](https://gravionlabs.github.io/poimen/guide/getting-started).

## The console

```sh
poimen            # the same spaces and agents in your terminal
poimen doctor     # check the setup
```

More in the [TUI guide](https://gravionlabs.github.io/poimen/guide/tui), the [console setup and CLI](https://gravionlabs.github.io/poimen/guide/console) and the [MCP guide](https://gravionlabs.github.io/poimen/guide/mcp).

## Contributing

Build, checks and the release flow: [CONTRIBUTING.md](CONTRIBUTING.md).
Architecture decisions: [docs/adr/](docs/adr/).
What comes when: the [milestones](https://github.com/GravionLabs/poimen/milestones) and the [open Epics](https://github.com/GravionLabs/poimen/issues?q=is%3Aissue%20state%3Aopen%20label%3Aepic).

*Poimen* (ποιμήν) is Greek for shepherd: `poimen-server` keeps the herd, poimen is the window you watch it through.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project, as defined in the Apache-2.0 license, is dual licensed as above, without any additional terms or conditions.
