# MCP write tools

Read before you touch a write tool, a start or prompt of an agent or `report_done`.

- A harness without hooks (opencode today) is started without a wait and stays `unknown`, while a user's own harness command is still waited for.
  The grant's agent limit counts reporting agents only, so such a start asks per call even when a grant would cover it.
- The `report_done` preamble is one line: a typed newline could submit the prompt early.
  A `/` command gets none.
- The dispatch id is made only once the prompt is about to be typed, so a refused prompt keeps the running dispatch.
  A report without `dispatch` and its deprecation note go after one release.
- Terminal ids are only unique per server, so `report_done` appends to a running run only when that run belongs to this machine's terminal.
- `prompt_agent` checks the limit gate before it asks for permission, slash commands included.
- A group prompt is the single-terminal prompt per target, so its rules hold per terminal.
  A hibernated terminal is skipped, because the text would reach its shell.
  Targets come from `Terminal::hook_agent_kind()`, never from `agent`: a program's own status (OSC 7501) can stay on a plain shell.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0012](../../adr/0012-mcp-server-for-agent-sessions.md): writes outside the caller's space need a confirmation.
- [ADR 0025](../../adr/0025-worktree-workers-open-in-the-calling-space.md): worktree workers open in the calling space.
- [ADR 0026](../../adr/0026-worktree-starts-need-no-confirmation.md): a worktree start needs no confirmation once allowed.
- [ADR 0033](../../adr/0033-limit-aware-pause-per-harness-account.md): limit-aware pause of agents per harness account.
- [ADR 0034](../../adr/0034-starts-in-another-space-without-asking-behind-a-setting.md): starts in another space without asking, behind a setting.
