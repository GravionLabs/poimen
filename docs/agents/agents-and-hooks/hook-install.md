# Hook installation

Read before you touch a hook installer, `poimen-server integration` or the hook offer of the app.

- A hook must never hold or fail its agent (the pause hook is the one exception): it is silent outside a poimen terminal, reads the first JSON value of stdin without waiting for EOF, is capped at 1.5 s and always exits 0.
  A report that does not get through is a line in `hooks.log` beside `server.json`.
- Stable and rc hooks coexist: each channel marks its entries and manages only its own, and a hook is silent in a terminal of the other channel.
- Installers never replace what the user wrote; where that is not possible they refuse, write nothing and say why.
- Tests of installers use temp directories and a faked runner, never the real home or the bundled binary.
- An account whose hooks live in its own directory gets its own status row and install (ADR 0031).
  Claude Code reads `CLAUDE_CONFIG_DIR/settings.json`, so an agent on such an account reports like one in `~/.claude`.
- The installed commands of Claude Code and Copilot also run under PowerShell 5.1 and 7 on the Windows CI runner, so a change of their quoting is checked there.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0022](../../adr/0022-first-run-setup-without-network-calls.md): first-run setup: skippable local steps, no network call of its own.
- [ADR 0031](../../adr/0031-accounts-per-agent-provider.md): accounts per agent provider: a config directory per account, no token.
