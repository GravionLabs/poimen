# Repository groups and source roots

## Repository groups

- An entry that is not `owner/repo` warns but stays and is accepted on write, so writing the whole list never drops an unknown or missing repository.
  A missing or repeated name or a non-string entry refuses the write.
- Reading the state of an entry never clones or fetches.
- The parser lives in the app like `snippets.rs`, as there is no user-config schema file.

## Source roots

- The legacy `<org>.visualstudio.com` and SSH forms of Azure DevOps are accepted and stored as `https://dev.azure.com/<org>/<project>`.
- Source roots are paths of this machine, so export leaves them out and import keeps the local list.

## Decisions

- [ADR 0029](../../adr/0029-multi-repo-task-spaces-and-repository-groups.md)
- [ADR 0030](../../adr/0030-azure-devops-access-and-source-roots.md)
