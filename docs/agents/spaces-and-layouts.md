# Spaces, layouts, projects and trust

Creating spaces, layouts, templates, the project file, worktrees, repositories and trust.
Notes follow the rules in `docs/agents-md-refs/notes.md`.
Read the topic file before you touch its topic.

- `spaces-and-layouts/creating-spaces.md`: before you touch `space.create`, `space.apply_layout`, "New space…", a linked issue or the start lane.
- `spaces-and-layouts/restart-and-first-start.md`: before you touch the rebuild of spaces after a server restart or the seeded defaults.
- `spaces-and-layouts/layouts-and-templates.md`: before you touch named layouts, space templates, the Layouts page or layout import and export.
- `spaces-and-layouts/project-file.md`: before you touch `.poimen/config.json`, setup, teardown, the workspace environment or the palette's project and detected entries.
- `spaces-and-layouts/trust.md`: before you touch project trust, agent script trust or the schedule consent, or add a runner of project commands.
- `spaces-and-layouts/bots-and-triggers.md`: before you touch "New bot…", GitHub triggers of a script or their polling.
- `spaces-and-layouts/worktrees.md`: before you touch the worktree of a task or pull request, `tasks.worktreeDir` or the copy of ignored files.
- `spaces-and-layouts/worktree-cleanup.md`: before you touch "Clean up merged tasks" or the removal of a worktree.
- `spaces-and-layouts/multi-repo.md`: before you touch multi-repo task worktrees, their dialog or their cleanup.
- `spaces-and-layouts/repositories.md`: before you touch `repo.ensure` or the repository list and clone of a source root.

## Decisions

Read the ADRs that bind your change before you make it; the topic files name those of one topic.

- [ADR 0011](../adr/0011-named-layouts-referenced-by-templates.md): named layouts, referred to by templates.
- [ADR 0040](../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md): agent scripts and their trust, triggered runs, bots and polled `gh` events.
- [ADR 0041](../adr/0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md): agents started without asking: worktree workers, other spaces and cleanup of finished worktrees.
- [ADR 0028](../adr/0028-user-defined-status-of-a-space-and-a-space-board.md): user-defined status of a space and a board of lanes; no automatic GitHub moves.
- [ADR 0029](../adr/0029-multi-repo-task-spaces-and-repository-groups.md): multi-repo task spaces and repository groups.
- [ADR 0030](../adr/0030-azure-devops-access-and-source-roots.md): Azure DevOps through the `az` CLI and source roots.