# Harnesses, starting and resuming agents

- A headless call gives the prompt to stdin (`printStdin`): on Windows an npm install is a `.cmd` shim, `cmd.exe` takes no newline in an argument and at most 8191 characters.
  All built-ins set it; before you set it for another CLI, pipe a prompt into it once.
  `copilot` needs `-s`, else it prints statistics beside the answer.
- The commit message button of the Changes view needs `printStdin` or a `{prompt}` in `printArgs`.
- Only a start in a task folder reaches further worktrees; templates, seeded layouts, agent actions and task modes start in the space's directory.
  The hibernation resume reads the reach before it takes the server lock.
- Claude Code project directory names collide, so a session file whose recorded `cwd` differs is skipped.
- Resume session is local only: remote machines are not supported.
- Codex is started like a harness without hooks, since its first report comes with its first turn.
  `prompt_unreported` types nothing once an agent has reported and ended: the shell would run the text.
  The server lists no agent then, so only a status history that moved on since the start tells it from one that has not reported yet.

## Decisions

- [ADR 0014](../../adr/0014-hibernate-idle-agents.md)
- [ADR 0029](../../adr/0029-multi-repo-task-spaces-and-repository-groups.md)
