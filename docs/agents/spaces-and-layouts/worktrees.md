# Worktrees

Read before you touch the worktree of a task or pull request, `tasks.worktreeDir` or the copy of ignored files.

## Task and pull request worktrees

- An existing worktree is never modified, and git runs with argv only.
- The folder form of `worktreeDir` is added to `info/exclude` once, when it is inside the repository and not already ignored.
- On Windows, paths that git prints with `/` are written with `\` (`worktree::listed_path`), and folder names come from `worktree_names.rs`.
- A new task branch starts from `origin/release/next`, else the default branch of `origin`, after a fetch.
- A pull request worktree only fast-forwards a local branch that exists.
- Azure DevOps has no `refs/pull/<nr>/head` (only `refs/pull/<nr>/merge`, the merge result), so its pull request is checked out by the source branch and one from a fork cannot be.

## Copied ignored files

- Files are copied only into a worktree that was just created.
- `.worktreeinclude` is part of the trust hash and listed as `worktree copy`, so a repository with only that file is asked too.
- Sources and gate are those of the main worktree.
- The copy never follows a symlink, never overwrites and refuses a source outside the main root or inside the new worktree.
  Nested worktrees come back from `git ls-files` as `dir/` and are skipped.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0041](../../adr/0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md): "Where a worker opens" and "Worktree starts".
