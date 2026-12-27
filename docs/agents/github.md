# GitHub views

The `gh` client, the GitHub tab (pull requests, issues, milestones), the task picker and Azure DevOps.
Notes follow the rules in `docs/agents-md-refs/notes.md`.
Read the topic file before you touch its topic; the topic files name the ADRs of their topic.

- `github/gh-client.md`: before you touch the `gh` client, its cache or errors, or add a `gh` write.
- `github/views.md`: before you touch the GitHub tab, its filter, the detail panes or how Markdown bodies are rendered.
- `github/pull-requests.md`: before you touch pull request actions, merge, checks, the failed check log or the sidebar chip.
- `github/issues.md`: before you touch listing, editing, creating or bulk changing issues and milestones.
- `github/task-picker.md`: before you touch the task picker, starting a task for an issue or opening an item from a link.
- `github/azure-devops.md`: before you touch the `az` client, Azure DevOps pull requests or work items.

## Decisions

- [ADR 0042](../adr/0042-own-backend-one-poimen-binary-and-built-in-github-views-and-harnesses.md): GitHub views and agent harnesses native in poimen, no herdr plugins.
- [ADR 0040](../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) "Bots" and "GitHub Agentic Workflows": bots and polled `gh` events; gh-aw files as agent scripts.
