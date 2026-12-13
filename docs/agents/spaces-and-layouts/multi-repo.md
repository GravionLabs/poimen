# Multi-repo tasks

Read before you touch multi-repo task worktrees, their dialog or their cleanup.

## Create

- An existing local branch is checked out as it is; a branch already checked out in another worktree is an error.
- A `setup` runs only when the project file is trusted at the worktree or at the clone; an untrusted one is reported and runs nothing.
- Any failure removes only what this call added, never an existing branch.
  `--force` is allowed there because the worktrees are new.
- Every repository is located or cloned before anything is created.
- The task record goes to `.poimen-task.json` in the task folder and to the space's server-owned `repos`, which is kept over the trust question.

## Cleanup

- A failed rule offers no removal: the single-repo rules per repository, no foreign entry in the task folder, no space with terminals both in and outside it and every worktree inside it.
- An error from `gh` counts as not merged.
- Not merged, commits on no remote branch (the branch then stays) and an untrusted teardown (skipped) need a confirmation, which covers only what the dialog showed.
- The cleanup reads the plan again and checks every worktree again after the teardowns; a failure before the first removal leaves everything.
- It closes the task's spaces, the focused one too, because the user picked it.
- The folder is never removed recursively.
- Remote machines are out of scope.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0029](../../adr/0029-multi-repo-task-spaces-and-repository-groups.md): multi-repo task spaces and repository groups.
