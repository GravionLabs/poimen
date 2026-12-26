# Azure DevOps

Read before you touch the `az` client, Azure DevOps pull requests or work items.

## Decisions

- [ADR 0030](../../adr/0030-azure-devops-access-and-source-roots.md): Azure DevOps through the `az` CLI and source roots.

## Client

- `az` runs as argv, never through a shell, with dynamic extension install off.
  poimen never runs `az login`, `az extension add` or `az devops configure --defaults`; an error names the command for the user.
- `az` is not started without an Azure DevOps repository.
- Free text goes as `--flag=value`, so a text starting with `-` is never an option.
- Legacy and ssh remotes are turned into percent-encoded `https://dev.azure.com/...` URLs.

## Pull requests

- Checks are the policy evaluations of an open pull request.
  The Pull requests page reads them for the newest 20 of a repository only, a few at a time.
- Review state: any vote of -10 or -5 means changes requested, else any 10 or 5 means approved; a vote of 0 means review requested.
- The rows are a table of their own, so selection, the detail pane and the inbox never see them.
  Agent actions reach a row through its `⋯` button and context menu only; palette entries and keys do not.
- A fork's source branch is not on `origin`, where one of the same name is another branch: an agent action must not read it.
- An `az` error leaves the sidebar chip empty and is logged once.

## Work items

- Names go into WIQL as string literals with doubled quotes.
- "Closed" is per work item type, so the query leaves out only state names closed in every type and the rest is filtered afterwards.
- "Assigned to me" is a second query with `@Me`, not a name comparison.
- The repository filter ignores case, because origins spell a project differently.
- A parent cycle is cut and still shown.
- Selection and the detail pane never see a work item; agent actions reach it through its `⋯` button and context menu only.
- The run of a work item is keyed by its project, not a repository: a pull request can have the same number in one.
