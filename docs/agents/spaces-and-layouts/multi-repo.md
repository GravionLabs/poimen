# Multi-repo tasks

## Create

- Any failure removes only what this call added, never an existing branch.
  `--force` is allowed there because the worktrees are new.
- The task record goes to `.poimen-task.json` in the task folder and to the space's server-owned `repos`, which is kept over the trust question.

## Cleanup

- A failed rule offers no removal: the single-repo rules per repository, no foreign entry in the task folder, no space with terminals both in and outside it and every worktree inside it.
- An error from `gh` counts as not merged.
- Not merged, commits on no remote branch (the branch then stays) and an untrusted teardown (skipped) need a confirmation, which covers only what the dialog showed.
- The cleanup reads the plan again and checks every worktree again after the teardowns.
- It closes the task's spaces, the focused one too, because the user picked it.
- The folder is never removed recursively.
- Remote machines are out of scope.

## Decisions

- [ADR 0029](../../adr/0029-multi-repo-task-spaces-and-repository-groups.md)
