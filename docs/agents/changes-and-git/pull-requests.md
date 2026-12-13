# Pull requests from the Changes tab

Read before you touch "Create pull request", stacked pull requests or the pull requests of a task space.

## One repository

- The button needs a pushed branch that is not the base and has no open pull request; that is read fresh with every list, and an error hides the button.
- Create never pushes or forces; the body goes to `gh` on stdin.
- A `gh` error stays in the dialog with every field.

## Stacks

- Nothing about a stack is persisted: it is derived from the base and head branches of the open pull requests.
- On a stacked branch the base scope compares against `origin/<base of the pull request>` and falls back to the repository base when that ref is missing.

## Task spaces

- "Create pull requests..." creates one by one, then rewrites each new body with links to the others, also those that existed before.
- A failure stops the run, keeps the fields and links what was created.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0029](../../adr/0029-multi-repo-task-spaces-and-repository-groups.md): multi-repo task spaces and repository groups.
