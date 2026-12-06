---
name: cleanup-merged-branches
description: Merged branches (local and on GitHub) and unused worktrees of all repos; dry run unless mode=apply
harness: claude
model: sonnet
tools:
  - Bash(git-cleanup-merged:*)
  - Bash(git-cleanup-merged inspect:*)
inputs:
  mode:
    description: "dry-run (only report) or apply (delete)"
    default: dry-run
  root:
    description: Folder that holds the clones
    default: ~/Source
  org:
    description: GitHub organization whose remote branches are cleaned
    default: your-org
timeout: 45m
---

Clean up merged branches and unused worktrees with the command `git-cleanup-merged`. Mode: {mode}.

1. If the mode is `apply`, run `git-cleanup-merged --apply --root {root} --org {org}`; otherwise run `git-cleanup-merged --root {root} --org {org}` (dry run, deletes nothing). Use no other way to delete anything: no `git`, no `gh`, no `rm`.
2. Each output line is `<DELETE|SKIP|ERROR> <kind> <repo> <branch|path> <sha> <reason>`.
3. For at most 15 SKIP lines with the reason `not merged` of kind `local` or `wt`, run `git-cleanup-merged inspect <repo> <branch>` (for a worktree: its branch, named in the reason) and judge whether the content is already in the default branch (empty `git cherry` with only `-`, or an empty last diffstat). Do not delete these; only list them.

Answer in German, short:
- Counts: deleted (or to be deleted) per kind and repo.
- All ERROR lines.
- Kept on purpose: open PRs, uncommitted changes, locked, in use, fresh.
- "Probably obsolete too": the inspected branches whose content is already in the default branch, with repo, branch and one line why, so the user can delete them by hand.
- With `apply`: the path of the backup file from standard error (it holds kind, repo, branch and SHA for a restore with `git branch <name> <sha>` or `gh api repos/<repo>/git/refs -f ref=refs/heads/<name> -f sha=<sha>`).
