# Worktree cleanup

Read before you touch "Clean up merged tasks" or the removal of a worktree.

- A candidate is a linked worktree whose branch is the head of a merged pull request, or `pr/<number>` of one (a fork's).
  The list keeps every pull request: forks often share a head name, and the match by number needs each.
  A detached one is listed as left without a command: removing it can lose commits that are on no branch.
  Its empty branch and `pr` 0 keep the wire shape of `worktree.cleanup`, so no protocol version changes.
- A `cleanup` command of a task mode replaces the built-in removal.
- Never removed: a dirty or untracked worktree, the main worktree, the worktree of the focused space, and `main`, `master`, `release/*` or the default branch of `origin`.
  Never `--force` or `-D`.
- A branch with commits on no remote branch (a squash merge) goes only when the head of its pull request has all its commits and a base has its content: the content alone would drop commits made after the merge, and the head alone a pull request merged into another base.
  For GitHub the head is read from `origin` of the clone, so `worktree.cleanup` needs no new field and an older app gets the rule from a newer server.
  On Azure DevOps the head comes from the `az` answer, because `refs/pull/<number>/head` is a ref of GitHub.
  A space with terminals outside the worktree is not closed.
- On Azure DevOps a pull request from a fork is left out, because no `pr/<number>` worktree is made for one.
  `az` answers from the 30 s cache of the client, so a pull request completed a moment ago can be missing from the next run.
- A project teardown runs before the removal.
- On a machine the merged pull requests come from the local `gh` and the machine's server cleans.
  The focused space counts only on its own machine.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0041](../../adr/0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md): "Cleanup of finished worktrees": only those `start_agent` created, never forced.
