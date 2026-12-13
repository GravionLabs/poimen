# Harnesses, starting and resuming agents

Read before you touch the harness registry, the start or prompt of an agent, the reach of a task or "Resume session".

- Harness argv templates expand per element and never go through a shell.
- An empty `printArgs` hides the commit message button of the Changes view.
- `addDirArgs` of `claude` uses the `--add-dir={dir}` form: `--add-dir` takes several values and would swallow the prompt after it.
- Only a start in a task folder reaches further worktrees; templates, seeded layouts, agent actions and task modes start in the space's directory.
  The hibernation resume reads the reach before it takes the server lock.
- `DEFAULT_PROMPT` ends with `{repos}`, which is empty outside a task, so a single-repository prompt is unchanged.
- Claude Code project directory names collide, so a session file whose recorded `cwd` differs is skipped.
- Resume session is local only: remote machines are not supported.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0014](../../adr/0014-hibernate-idle-agents.md): hibernate idle agents, off by default.
- [ADR 0029](../../adr/0029-multi-repo-task-spaces-and-repository-groups.md): multi-repo task spaces and repository groups.
