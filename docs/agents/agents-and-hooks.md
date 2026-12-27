# Agents, hooks and harnesses

Agent status hooks, integrations, harnesses, agent actions, workers and limits.
Notes follow the rules in `docs/agents-md-refs/notes.md`.
Read the topic file before you touch its topic.

- `agents-and-hooks/hook-install.md`: before you touch a hook installer, `poimen-server integration` or the hook offer of the app.
- `agents-and-hooks/status.md`: before you touch status reports, their mapping onto panes, the attention, silent or warning marks, the `notify` hooks or system notifications.
- `agents-and-hooks/integrations.md`: before you touch the hook integration of Codex, Copilot CLI, Gemini CLI or opencode.
- `agents-and-hooks/harnesses.md`: before you touch the harness registry, the start or prompt of an agent, the reach of a task or "Resume session".
- `agents-and-hooks/agent-actions.md`: before you touch `github.agentActions`, their dialog, buttons or palette entries or the run badges.
- `agents-and-hooks/workers.md`: before you touch a start by `poimen mcp`, the worktree or cross-space start rule, worker rows or the cleanup of worktrees.
- `agents-and-hooks/limits.md`: before you touch the pause hook, the signal, the Copilot quota, reported limits, the limits of Codex or API-key budgets.
- `agents-and-hooks/sandbox.md`: before you touch the sandbox profiles, the `srt` settings or what starts under them.
- `agents-and-hooks/sandbox-boundary.md`: before you touch what a sandboxed process may ask of the server, a git call or the sockets a sandbox hides.
- `agents-and-hooks/gh-aw-act.md`: before you plan or try to run a compiled gh-aw workflow with `act`.

## Decisions

Read the ADRs that bind your change before you make it; the topic files name those of one topic.

- [ADR 0042](../adr/0042-own-backend-one-poimen-binary-and-built-in-github-views-and-harnesses.md): GitHub views and agent harnesses native in poimen, no herdr plugins.
- [ADR 0044](../adr/0044-sandbox-profiles-for-agent-processes.md): sandbox profiles (`none`, `worktree`, `offline`) for agent processes through `srt`.
