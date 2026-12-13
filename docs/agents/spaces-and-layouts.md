# Spaces, layouts, projects and trust

Creating spaces, layouts, templates, the project file, worktrees, repositories and trust.
Notes follow the rule in `AGENTS.md`, Areas.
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
- [ADR 0019](../adr/0019-agent-scripts-format-and-runner.md): agent scripts: Markdown with frontmatter, listed tools only, trust per file.
- [ADR 0020](../adr/0020-triggered-runs-of-agent-scripts.md): triggered runs of agent scripts, scheduled by `poimen-server`.
- [ADR 0025](../adr/0025-worktree-workers-open-in-the-calling-space.md): worktree workers open in the calling space.
- [ADR 0026](../adr/0026-worktree-starts-need-no-confirmation.md): a worktree start needs no confirmation once allowed.
- [ADR 0027](../adr/0027-remove-the-worktrees-of-finished-workers.md): remove the worktrees of finished workers, only those `start_agent` created, never forced.
- [ADR 0028](../adr/0028-user-defined-status-of-a-space-and-a-space-board.md): user-defined status of a space and a board of lanes; no automatic GitHub moves.
- [ADR 0029](../adr/0029-multi-repo-task-spaces-and-repository-groups.md): multi-repo task spaces and repository groups.
- [ADR 0030](../adr/0030-azure-devops-access-and-source-roots.md): Azure DevOps through the `az` CLI and source roots.
- [ADR 0034](../adr/0034-starts-in-another-space-without-asking-behind-a-setting.md): starts in another space without asking, behind a setting.
- [ADR 0036](../adr/0036-bots-and-polled-github-triggers.md): bots and polled `gh` events.
