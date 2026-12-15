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
    <picture>
      <source media="(prefers-color-scheme: light)" srcset="site/public/screenshots/window-light.png">
      <img alt="The poimen window: spaces in the sidebar, agents in tabs, their status at a glance" src="site/public/screenshots/window-dark.png" width="900">
    </picture>
  </a>
</p>

## Why poimen

- **Terminals survive** — close the app, update it, let it crash: your agents keep running and you reattach.
- **Remote machines** — spaces and agents of another computer next to yours, over SSH, no open port.
- **One server, two clients** — the desktop app and the `poimen` console see the same terminals.
- **Agents lead agents** — an MCP server lets an agent start, watch and prompt others, with grants and usage-limit pauses.
- **Any harness** — Claude Code, GitHub Copilot CLI, Gemini CLI, opencode or your own command.
- **Review like a PR** — diff, line comments back to the agent, commit and push; GitHub and Azure DevOps views.

## Install

| System | How |
|---|---|
| macOS (Apple Silicon) | `.dmg` from the [download page](https://gravionlabs.github.io/poimen/download) |
| Windows x64 | `-setup.exe` or `.msi` |
| Debian, Ubuntu | `.deb` |
| Fedora, openSUSE | `.rpm` |
| Arch Linux | `yay -S poimen-bin` |
| Any Linux | `.AppImage` |

Nothing else to install: the server ships inside.
First steps: [Getting started](https://gravionlabs.github.io/poimen/guide/getting-started).

## The console

```sh
poimen            # the same spaces and agents in your terminal
poimen doctor     # check the setup
```

More in the [console guide](https://gravionlabs.github.io/poimen/guide/console) and the [MCP guide](https://gravionlabs.github.io/poimen/guide/mcp).

## Contributing

Build, checks and the release flow: [CONTRIBUTING.md](CONTRIBUTING.md).
Architecture decisions: [docs/adr/](docs/adr/).

*Poimen* (ποιμήν) is Greek for shepherd: `poimen-server` keeps the herd, poimen is the window you watch it through.

## License

[MIT](LICENSE)
