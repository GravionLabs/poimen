# GitHub views

The `gh` client, the GitHub tab (pull requests, issues, milestones), the task picker and Azure DevOps.
Notes follow the rule in `AGENTS.md`, Areas.
Read the topic file before you touch its topic; the topic files name the ADRs of their topic.

- `github/gh-client.md`: before you touch the `gh` client, its cache or errors, or add a `gh` write.
- `github/views.md`: before you touch the GitHub tab, its filter, the detail panes or how Markdown bodies are rendered.
- `github/pull-requests.md`: before you touch pull request actions, merge, checks, the failed check log or the sidebar chip.
- `github/issues.md`: before you touch listing, editing, creating or bulk changing issues and milestones.
- `github/task-picker.md`: before you touch the task picker or starting a task for an issue.
- `github/azure-devops.md`: before you touch the `az` client, Azure DevOps pull requests or work items.

## Decisions

- [ADR 0004](../adr/0004-native-views-for-herdr-plugins.md): herdr plugin integration, removed by ADR 0005.
- [ADR 0005](../adr/0005-github-views-and-agent-harnesses.md): GitHub views and agent harnesses native in poimen, no herdr plugins.
- [ADR 0036](../adr/0036-bots-and-polled-github-triggers.md): bots and polled `gh` events.
- [ADR 0038](../adr/0038-github-agentic-workflows-in-poimen.md): GitHub Agentic Workflows (gh-aw) as agent scripts.
