# Pull requests and checks

Read before you touch pull request actions, merge, checks, the failed check log or the sidebar chip.

## Actions and merge

- Writes are hidden without `viewerCanUpdate`; review actions are hidden on the user's own pull requests.
- Merge reads the detail again and refuses unless the merge state is clean enough and the repository allows the method, because the pane can be stale.
- "Merge when ready" (`gh pr merge --auto`) does not need a clean merge state.

## Checks

- A check result seen for the first time (app start, a new commit) is not news; each head commit is reported once.
- The watcher only polls while a watched pull request has a pending check, every 30 s, which matches the client cache.
- The failed check log is read only for an Actions run of the repository itself, with digit-only ids, because the URL comes from GitHub data.
  Only the end of a long log is kept.

## Sidebar chip

- A closed pull request shows only when the branch has no open or merged one; only open ones are watched.
- A status is never color alone, so the checks have an icon beside the tint.
- The chip is opaque and the number stays in the text color, so every bundled color scheme keeps its contrast.
