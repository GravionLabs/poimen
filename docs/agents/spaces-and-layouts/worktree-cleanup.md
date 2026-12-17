# Worktree cleanup

Read before you touch "Clean up merged tasks" or the removal of a worktree.

- A candidate is a linked worktree whose branch is the head of a merged pull request.
- A `cleanup` command of a task mode replaces the built-in removal.
- Never removed: a dirty or untracked worktree, the main worktree, the worktree of the focused space, and `main`, `master`, `release/*` or the default branch of `origin`.
  Never `--force` or `-D`: the branch goes only when every commit is on a remote branch.
  A space with terminals outside the worktree is not closed.
- A project teardown runs before the removal.
- On a machine the merged pull requests come from the local `gh` and the machine's server cleans.
  The focused space counts only on its own machine.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0041](../../adr/0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md): "Cleanup of finished worktrees": only those `start_agent` created, never forced.
