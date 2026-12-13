# Repository groups and source roots

Read before you touch `repoGroups`, `sourceRoots` or their pages and dialogs.

## Repository groups

- A group never stores a path: an entry resolves to the clone under `reposDir`.
- An entry that is not `owner/repo` warns but stays and is accepted on write, so writing the whole list never drops an unknown or missing repository.
  A missing or repeated name or a non-string entry refuses the write.
- Reading the state of an entry never clones or fetches.
- The parser lives in the app like `snippets.rs`, as there is no user-config schema file.

## Source roots

- The legacy `<org>.visualstudio.com` and SSH forms of Azure DevOps are accepted and stored as `https://dev.azure.com/<org>/<project>`.
- The root of a directory is the longest match by path segments, with the case rules of the file system.
- Source roots are paths of this machine, so export leaves them out and import keeps the local list.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0029](../../adr/0029-multi-repo-task-spaces-and-repository-groups.md): multi-repo task spaces and repository groups.
- [ADR 0030](../../adr/0030-azure-devops-access-and-source-roots.md): Azure DevOps through the `az` CLI and source roots.
