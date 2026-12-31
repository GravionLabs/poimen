# Repositories and source roots

- The server lists and clones, so a machine uses its own source roots.
- A directory counts as the clone only when its `origin` is that repository.
- A GitHub source root of the owner wins over `reposDir`, except when only the `reposDir` path holds a clone.
- Azure DevOps clones use the URL of the listing, `https` only.
- An authentication failure keeps git's message and adds a hint; nothing retries with a token.

## Decisions

- [ADR 0030](../../adr/0030-azure-devops-access-and-source-roots.md)
