# Usage limits and the start gate

Read before you touch limit readings, their polling or the start gate.

- Readings are kept in memory only.
  A failed poll keeps the last reading and records the error without the token; 429 and network errors back off.
- Accounts are polled only while a terminal runs a Claude agent of them or a client is subscribed.
- The `default` account is `~/.claude`, whatever `CLAUDE_CONFIG_DIR` says.
- Each server polls its own accounts; the local one forwards nothing from a remote machine.
- The Keychain item of a named config directory is `Claude Code-credentials-<first 8 hex of sha256(dir)>`; this is still to be confirmed on a Mac.
- The start gate fails open: no reading, one with an error or a stale one allows the start and logs it.
- MCP `start_agent` and the scheduler gate on the `default` account and only programs `claude`, `copilot` or `codex`, and `opencode` with a model (on the budget of its provider; not in scheduled script runs); app starts and `prompt_agent` also gate named accounts (`settings/limits.md`, `console/mcp-writes.md`).
- Scripts of remote machines, which an app starts, are not gated.
- The Copilot quota is in `agents-and-hooks/limits.md`.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0033](../../adr/0033-limit-aware-pause-per-harness-account.md): limit-aware pause of agents per harness account.
