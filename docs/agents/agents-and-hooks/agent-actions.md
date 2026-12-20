# Agent actions and run badges

Read before you touch `github.agentActions`, their dialog, buttons or palette entries or the run badges of issues and pull requests.

- Actions are prompt templates so that poimen starts agents without knowing a skill.
- Project actions apply only when the project is trusted.
  They are edited in the config file only; the settings list them read-only.
- Placeholders expand in one pass into one argv element, so a title cannot inject a placeholder or an argument.
- `on: "milestone"` actions are offered only as presets of the deliver dialog, and only they may use `{milestone}`.
- Actions that push to the head (fix checks, resolve conflicts) are not offered for a pull request from a fork.
- `{log}` is a file that exists only once the pull request worktree does, so the action is planned again with its path.
  The server excludes that file from git.
- Run badges are in memory only, so a restart of the app forgets them.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0042](../../adr/0042-own-backend-one-poimen-binary-and-built-in-github-views-and-harnesses.md): GitHub views and agent harnesses native in poimen, no herdr plugins.
