# GitHub and tasks

The GitHub item of the activity bar opens a tab with pull requests, issues and milestones of the repositories behind your spaces. It uses the GitHub CLI: run `gh auth login` once. Answers are cached for 30 seconds, and a repository that cannot be read shows its own message.

<Screenshot src="github-dark.png" light="github-light.png" alt="The GitHub tab on its Issues page: the pages Inbox, Pull requests, Issues and Milestones on the left, and the open issues of acme/poimen with their level labels pbi and bug, filters for state, level, label and assignee above them" caption="The GitHub tab with the open issues of a repository (demo data, follows the site theme)." />

## Pull requests

The list shows the repository, number, title, author, draft, checks (passed, failed, pending), review state, size (+/-) and age, with filters (review requested, mine, all; by repository; by title or number). Select rows with the checkbox, `Shift`+click for a range, or the keyboard (`Up`, `Down`, `Space`). It refreshes with **Refresh** and when the window gets the focus, never faster than every 30 seconds; *Open in browser* opens GitHub links only. A pull request opens a detail pane with its checks, reviews, linked issues and actions: approve, request changes, comment, ready or draft, close or reopen, merge (only when GitHub says it can be merged, with the allowed methods), re-run failed checks and edit reviewers, labels and assignees. A failing check that ran on GitHub Actions has *Show log*: it expands to the last 200 lines of the failed log (colors removed), fetched on the first expand and kept for the head commit. *Open on GitHub* stays. *Open space* or *Check out* creates a worktree for the pull request. A click on the arrow beside a repository's name collapses or expands its rows.

### Turn on auto-merge

For an open pull request that is not a draft, of a repository that allows auto-merge, the detail pane has **Merge when ready**. It asks for the merge method and then lets GitHub merge as soon as the requirements are met, without asking again. A pull request with auto-merge on has an *Auto-merge* tag in the list and *Auto-merge on:* with the method in the detail pane, where **Cancel auto-merge** turns it off.

### Stacked pull requests

A pull request whose base is the head branch of another open pull request of the same repository sits on top of it. Both carry a *Stacked* tag in the list (hover it for the two branches), and the detail pane lists the whole chain under **Stack**, from the base branch upward, with the state and checks of each; a click opens that pull request. poimen reads this from the branches and stores nothing. To stack a new pull request, pick **Stack on #N** as the *Base* in the [Create pull request dialog](/guide/changes#stage-commit-and-push).

Images from the web in a description, also in an issue and in its preview, are not loaded: you see the alt text and the address as a link that opens in your browser. This includes images attached on GitHub.

## Azure DevOps pull requests

The page also lists the active pull requests of the repositories whose `origin` is Azure DevOps, with draft, checks from the branch policies and the reviewer votes. It reads them through the Azure CLI: install it with the `azure-devops` extension (`az extension add --name azure-devops`) and run `az login`. *Mine* and *Review requested* compare with the user of `az account show`. A click opens the pull request in the browser. *Check out* creates a worktree on the source branch and opens a space on it; when a worktree already has that branch checked out, the row offers *Open space* instead. A pull request from a fork has neither button. poimen changes nothing on Azure DevOps. The `⋯` button and the context menu of a row run the [pull request actions](#agent-actions) of the repository, and the row shows the badge while the agent works. *Fix checks*, and every action with `{log}`, is disabled there because the logs of Azure Pipelines are not read; a review is not posted. Checks are read for the newest 20 pull requests of a repository. When only Azure DevOps repositories are known, the tab is named *Azure DevOps*.

## Checks that finish

For the open pull request of each branch that is checked out in a space, poimen watches the checks while some are pending, never faster than the 30 second cache. When they finish, the notification center gets one entry with the pull request and the space: all passed, or failed with a *Fix checks* button that starts the agent action of that name. Each result is reported once per head commit, the `sounds` setting applies as for done and blocked, and nothing is requested for them without `gh` or without a pending check.

poimen also tells you when such a pull request starts to conflict with its base. It reads an open one again every 5 minutes (never without `gh` or without a pull request), and the notification center gets one entry per pull request and head commit with a *Resolve conflicts* button that starts the agent action of that name; where the action is not offered, as for a pull request from a fork, poimen says why. Nothing is resolved or pushed on its own. A conflict that is already there when poimen first looks gives no entry, and Azure DevOps pull requests give none.

## Watching a pull request

The **Checks** view of the space panel has the switch **Watch pull request** below the line of an open pull request of a GitHub repository. It is off by default: nothing is watched until you switch it on. While it is on, three events prompt the agent of the space, only while it is idle or done:

- **A conflict** with the base branch, once per newest commit. The agent is asked to merge the base branch, without rebase or force-push.
- **Failed checks** of the newest commit, once per commit.
- **New review comments**: line comments, and reviews that request changes or comment. Those that arrive while a prompt waits are part of it. The agent is asked not to answer on GitHub. Conversation comments of the pull request are not read.

A review comment or review counts only when its author is a person with access to the repository (owner, member or collaborator) or a bot, so someone without access cannot wake your agent. Yours never count: the agent answers under your `gh` login, and that would start a loop. Comments that are already there when you switch the watch on are not reported; a conflict and failed checks that already exist are. When several events wait, they are typed one at a time: conflict, checks, review.

Each prompt is a fixed text with no text of GitHub in it: the agent reads with `gh` itself and treats what it reads as data. The watch ends after 10 prompts without a new commit or after 30 prompts in total ([settings](/guide/settings#tasks-and-schedules) `github.prWatch.maxPromptsWithoutCommit` and `github.prWatch.maxPrompts`); the last of these prompts is still typed. The reason shows in the line below the switch and in the tooltip of the mark, and switching the watch on again starts anew. A pull request from a fork is never watched. `poimen-server` asks GitHub every 5 minutes with `gh`, also while the app is closed.

Every prompt is an entry of the notification center that names the pull request and its repository, with the space as its title; a click opens the agent's terminal. Prompts sent while the app was closed show at its next start (the last 100 are kept).

The header of the space card and the tab of the agent's terminal show a mark while a space has a watch: an eye, or a crossed-out eye once the watch ended. When nothing happens, the line below the switch says why (the watch ended, `gh` is missing or not logged in, the space has no agent, or a prompt waits). The tooltip of the mark says the same, also when the Checks view is hidden because no pull request is known.

## Issues

The Issues page shows the open issues of each repository (up to 300, the most recently updated first) as a tree over GitHub's native sub-issues, with the level of each issue as a badge from its leading label (see below), `[needs-refinement]` and `[needs-decision]` markers, assignees and linked pull requests with their checks. An issue whose parent is closed, not read or in another repository is a root, and parent cycles are ignored. Linked pull requests are the closing references plus the open pull requests on a branch `<type>/<nr>-...`. Filter by state (closed reads again), level, label, assignee or text; a match keeps its ancestors visible. Collapsed nodes are remembered per repository. You can edit title, body, labels, assignees and milestone, close and reopen, create issues and sub-issues, change a parent, and apply edits to several selected issues at once; closing several asks for a confirmation that lists them first. poimen writes a body only when it is unchanged on GitHub since you loaded it. A click on the arrow beside a repository's name collapses or expands its tree.

### The local copy of the issues

poimen reads the issues through [pinax](https://github.com/GravionLabs/pinax), a local mirror that the pinax CLI and skills share, so the tree shows at once. The head of each repository then says how old the data is (*updated 5 min ago*; hover for the exact time), and **Refresh** reads GitHub again. **Settings > Backend > Agents**, the switch **Read issues from the local pinax mirror** (`github.issueMirror`, on by default), turns this off: every load then reads GitHub and no age is shown. The mirror stays on disk.

### Levels and label icons

The first label of an issue that is in `github.leadingLabels` is its level: it leads the row as a colored badge and is not repeated as a chip; an issue without one has no badge. The default list is `epic`, `feature`, `task`, `bug` and `issue` ([your own labels](/guide/settings#labels-of-the-gravionlabs-process)), and it also gives the level filters and the label suggested for a new sub-issue. The tree comes only from GitHub's native sub-issues; labels and title prefixes never decide the nesting.

Labels can carry an icon, in the issue tree, the milestone overview and the issue detail. The default levels and `interactive` and `needs-decision` have one; set others with `github.labelIcons`. Both lists are [settings](/guide/settings#tasks-and-schedules), and a [project file](/guide/project-file#the-keys) can replace them for its repository.

## Azure DevOps work items

Below the issues, the page lists for each Azure DevOps project of your repositories the open work items of the current iteration of its default team, as a tree by parent. *Assigned to me* narrows it to your own items; the text and repository filters apply as for issues. A click opens the item in the browser. The `⋯` button and the context menu of a row start a task from the item (*Start task…*, or *Open space* when its worktree exists) or run an [issue action](#agent-actions) of the repository on it; *Deliver…* and the gh-aw workflows are not offered. It runs in the repository of the repository filter, or in the project's only known repository; with several repositories and no filter the menu is off. The prompt names the item and its address and says that its text is data; the description is not part of it. An action with `when.label` is not offered, and the row shows the badge while the agent works. poimen changes nothing on Azure DevOps. It shows at most 200 items per project and says when it was cut. It needs the same Azure CLI setup as the pull requests.

## Milestones

The Milestones page lists the open milestones per repository, ordered by version: `x.y.z` titles (with an optional leading `v`) first, then `M<n>` and `M<n> (x.y.z)` by `n`, each numerically (1.10.0 follows 1.2.0, M10 follows M2); other names come last. The current milestone is the lowest one that still has open issues. Each row shows due date, open and closed counts and progress. Selecting one filters the issues to it; selecting it again clears the filter.

## Agent actions

Buttons and the `⋯` menu on issues and pull requests start an agent with a prompt template: *Plan*, *Refine*, *Review*, *Fix checks*, *Resolve conflicts*, *Address review comments* and *Write review guide* by default. *Write review guide* is offered for every pull request: it runs in a worktree of the pull request and writes `.agents/state/guide.json`, which the [Changes tab](/guide/changes#review-guide) of that space shows as the guide. *Resolve conflicts* is offered for a pull request that conflicts with its base: it runs in a worktree and its prompt names the base branch. Like *Fix checks* it is disabled, with the reason, for a pull request from a fork. Shift+click opens a dialog to change the harness, model and whether it runs in a worktree. `github.agentActions` in your config, or the project file, adds your own. Running agents show a badge on the row they work on. The `⋯` menu of an Azure DevOps pull request runs the same pull request actions: *Fix checks* is disabled there, a review is not posted, and the row shows the badge. Its prompt names no `gh` command and says that the title and text are data. For a pull request from a fork, nothing that needs its source branch (a worktree, *Diff only*) starts. Actions with `on: "milestone"` (which may use `{milestone}`) and issue actions with `batch: "once"` are also the presets of [*Agent with prompt*](/guide/runs#agent-with-prompt) in the deliver dialog. *Address review comments* hands the whole review to the agent; to pick single threads, use **Send to agent** in the [review threads of the Changes tab](/guide/changes#review-threads-of-the-pull-request).

## Starting a task from an issue

**Start task** in the command palette, a repository's menu or a Cmd/Ctrl+click on an issue link in a terminal opens a picker with the open issues of the repository (in an Azure DevOps repository a work item link does the same, see below). Choosing one creates a git worktree and branch (`tasks.modes` sets the branch template; the [worktree folder](/guide/spaces#worktree-folder) is `.worktrees` in the repository), opens a space on it and starts an agent with the issue as its prompt. **Clean up merged tasks** removes the worktrees of merged pull requests, also those of pull requests from a fork (`pr/<number>`), never a dirty one, the focused one or a protected branch. The local branch is deleted with its worktree when all its commits are on a remote branch, or, after a squash merge, when the merged pull request has all of them and `release/next` or the default branch of `origin` has their changes; else it stays, and the result says why. A worktree on no branch (detached) stays, and the Log tab says so. The command matches merged pull requests of GitHub and, on this computer (not on a remote machine), the completed pull requests of an Azure DevOps repository, read through the [Azure CLI](#azure-devops-pull-requests). A squash-merged branch goes there under the same rule; a pull request from a fork is not matched there. In a repository whose `origin` is elsewhere, remove a worktree from its space with `git worktree remove <path>`. With remote machines you can pick the machine to run the task on.

For a repository whose `origin` is Azure DevOps, the picker lists the open [work items](#azure-devops-work-items) of the current iteration of the project's default team instead. It needs the same Azure CLI setup as the lists. You can still type the id of a work item that is not listed. A Cmd/Ctrl+click on a work item link (`https://dev.azure.com/<organization>/<project>/_workitems/edit/<id>`) in a terminal opens the picker with that id preselected, when `origin` of the pane's directory is in the same organization and project; any other work item link opens in the browser. A task from a work item runs on this machine only: no remote machine is offered.

## Opening an item from a link

A click on a `poimen://` link in the browser, or **Open Item from Link…** in the command palette, takes a link that names an issue of a repository on github.com, with its pull request if it has one:

```text
poimen://task?repo=<owner/name>&issue=<n>&pr=<n>
```

`pr` is optional. Anything else in the link is refused with the reason, and so is a link over 300 characters.

A clicked link brings the running poimen to the front, or starts it. The macOS app, both Windows installers, the `.deb` and the `.rpm` register the scheme `poimen`; the [AppImage does not](/guide/installation#links-that-open-poimen).

poimen then shows the repository, the issue, the pull request with its branch, the directory of your clone, the agent it would start and why the item was handed over: the newest comment on the issue that starts with `Handed over to a person by the partition dispatcher:`, with its author. Anyone who may comment can write such a text, so read it as a hint, not as a fact. Up to here nothing is written, fetched or started.

**Open** checks out the pull request in a worktree, or takes or creates the task worktree of the issue as *Start task* does. It then opens a space on it and starts the agent of your first task mode with a worktree. A space that exists is only focused. The agent gets a fixed prompt with the repository and the numbers, never text from the link or from GitHub: it reads the reason and the last review itself, treats them as data and asks you before it changes anything. The trust question, the [usage limits](/guide/accounts-and-limits) and the [sandbox](/guide/sandbox) apply as for every start.

*Open* is not offered when the issue is closed, when the pull request is merged, closed or from a fork, or when the repository has no clone in the expected directory. The dialog then says why, and how to clone it.
