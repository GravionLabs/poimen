# Staging, commits, conflicts and sync

## Stage, discard, commit, push

- Git runs with argv only, paths after `--` and never outside the repository, with `GIT_TERMINAL_PROMPT=0` and a timeout; URL credentials are redacted.
- Commit is allowed on any branch.
- Discard cannot be undone (untracked files are deleted), so it asks first.
  A restore of a tracked file during an operation drops one side of it, and Continue then loses the commit.

## Operations and conflicts

- The operation is detected through `git rev-parse --git-path`, so linked worktrees work.
- Continue runs with `GIT_EDITOR=true`.
- Skip and interactive rebase editing are out of scope.
- The conflict parser restarts a block at a nested `<<<<<<<` and ignores an unclosed one.
- "Resolve with agent" is a plain prompt, not an agent action (the pull request action `resolve-conflicts` is separate).
  It forbids the agent to continue, abort or rebase again.

## Commit message

- An error or cancel of Generate leaves the commit box as it was.

## Fetch and pull

- Pull is fast-forward only and refuses a dirty tree, a detached HEAD, a missing upstream or a diverged branch with the reason.
- "Fetch all" searches only to a fixed depth and skips `node_modules` and linked worktrees.
