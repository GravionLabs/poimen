# Repositories and source roots

Read before you touch `repo.ensure` or the repository list and clone of a source root.

- The server lists and clones, so a machine uses its own source roots.
- A directory counts as the clone only when its `origin` is that repository.
  An existing target that is anything else is a `conflict` and is never written into.
- A GitHub source root of the owner wins over `reposDir`, except when only the `reposDir` path holds a clone.
- Azure DevOps clones use the URL of the listing, `https` only.
- An authentication failure keeps git's message and adds a hint; nothing retries with a token.
- Tests fake `gh`, `az` and `git` on the server (`set_gh`, `set_az`, `set_git`).

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0030](../../adr/0030-azure-devops-access-and-source-roots.md): Azure DevOps through the `az` CLI and source roots.
