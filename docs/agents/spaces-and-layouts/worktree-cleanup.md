# Worktree cleanup

- The list of merged pull requests keeps every one: forks often share a head name, and the match by number needs each.
  A detached worktree is listed as left without a command: removing it can lose commits that are on no branch.
  Its empty branch and `pr` 0 keep the wire shape of `worktree.cleanup`, so no protocol version changes.
- A branch with commits on no remote branch (a squash merge) goes only when the head of its pull request has all its commits and a base has its content: the content alone would drop commits made after the merge, and the head alone a pull request merged into another base.
  For GitHub the head is read from `origin` of the clone, so `worktree.cleanup` needs no new field and an older app gets the rule from a newer server.
  On Azure DevOps the head comes from the `az` answer, because `refs/pull/<number>/head` is a ref of GitHub.
  A space with terminals outside the worktree is not closed.
- On Azure DevOps a pull request from a fork is left out, because no `pr/<number>` worktree is made for one.
  `az` answers from the 30 s cache of the client, so a pull request completed a moment ago can be missing from the next run.
- A project teardown runs before the removal.
- The focused space counts only on its own machine.

## Decisions

- [ADR 0041](../../adr/0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md): "Cleanup of finished worktrees".
