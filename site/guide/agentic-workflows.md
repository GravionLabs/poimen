# GitHub Agentic Workflows

> **Experimental.** In 1.0 as experimental: this support carries none of the 1.0 compatibility promises, and its format may still change (ADR 0039).

[GitHub Agentic Workflows](https://github.github.com/gh-aw/) (gh-aw) define an agent in a Markdown file with frontmatter. `gh aw compile` turns the file into a `.lock.yml` workflow that GitHub Actions runs. poimen lists these files beside your [agent scripts](/guide/scripts), runs them on this computer (also on a schedule or a GitHub event), and runs, tries and cancels them on GitHub.

<Screenshot src="agentic-workflows-dark.png" light="agentic-workflows-light.png" alt="The Scripts tab of a space with two GitHub Agentic Workflows, issue-triage and pr-summary, marked gh-aw, with their Run on GitHub, Try in a scratch repository and Run buttons" caption="The Scripts tab: the gh-aw workflows of the repository, with the actions that run them (demo data)." />

## Where the workflows are listed

- The Scripts tab lists the files `.github/workflows/*.md` of the repository of the focused space with the project scripts. Each has a **gh-aw** tag. Other GitHub Actions workflows are not read.
- A workflow is compiled when its `.lock.yml` file is next to it. Only a compiled workflow can run on GitHub; the row of one that is not says *not compiled*.
- The notices under a row say what a local run does not do, and which safe outputs of the workflow are not collected.
- *Invalid* marks a workflow poimen cannot run; the row names the reason.
- The title of a workflow opens no editor: edit the file in the repository.

## Trust

A workflow is trusted by its content, per file hash, as a project script is. *Not trusted* and *Changed* mark a file that needs trust again. A change to the file asks again.

## Running locally

Click **Run** on a row in the Scripts tab, or pick the workflow in the agent action menu of an issue or pull request, under *Agentic workflows*. A workflow may ask for its inputs first.

A workflow that reads `${{ github.* }}` needs an issue or a pull request. The Scripts tab disables its Run with *runs only on an issue or pull request*; the agent action menu runs it on the item you chose there.

A local run does not reproduce GitHub's network firewall and its threat detection. Each local run says so: *Runs locally: no network firewall and no threat detection of GitHub Agentic Workflows*. This is why trust covers the file and not what the agent writes.

## Safe outputs

When a workflow declares `safe-outputs` and uses the Claude harness, the run gets their tools. A call to one of them writes nothing to GitHub: `poimen-server` keeps it as an item of the run. Other harnesses get no safe-output tools, and neither does a run on a remote machine.

poimen applies `create-issue`, `add-comment`, `add-labels` and `create-pull-request`. It lists the other outputs of the workflow as *unsupported*, and the run has no tool for them.

When a run you started in poimen ends with items, the dialog *Safe outputs of …* opens. It shows each item with its target, title, labels, text and, for a pull request, the changes of the run's directory (up to 1 MiB).

- **Approve and apply** writes that one item to GitHub under your `gh` login and shows the link. **Try again** repeats a failed one.
- **Drop** discards the item.
- **Close** writes nothing more. The preview of a run you started yourself does not open again; that of a [triggered run](#schedules-and-github-events) stays in the Runs view.

A pull request is made from a new branch, named after the one the agent asked for with a suffix, and targets the default branch of the repository. Your checkout stays as it is. It is pushed only to `origin`, only when `origin` is the repository of the item, and never when the changes touch `.github/workflows/`.

## Schedules and GitHub events

A workflow can also start without a click, while `poimen-server` runs, also when the app is closed. This works for a space on this computer and needs the Claude harness. It reads these keys of `on:`:

- `schedule`: a cron expression, or one of gh-aw's forms such as `daily`, `weekly on monday around 9am` or `every 2h`. Times are UTC unless an entry names a `timezone`. poimen picks the time of a fuzzy form itself, so it differs from the one of the compiled workflow.
- `slash_command` and `label_command`: a `/name` that is the first word of a new issue, pull request or comment, or a label that is added.
- `issues` and `pull_request`: an issue or pull request that is opened, closed, reopened, labeled, unlabeled, assigned or unassigned, and a pull request that is ready for review.

To switch a workflow on:

1. Give your consent in the trust dialog, after checking the triggers and the tools. A workflow that is not trusted yet shows the dialog on its first run, with **Trust, schedule and run**; one that runs on events only is run from an issue or pull request. A workflow you trusted with **Trust for manual runs only** is tagged *Schedule needs consent*: click **Review schedule**, then **Trust and schedule**.
2. Tick **Schedule on/off** on the row, or the workflow under **Settings > Workspace > Schedules**. A workflow is off until you do, unlike an agent script: a compiled one also runs on GitHub, so it would run twice.

The row shows the next run, *Last trigger:* with the event that fired last, and *Not scheduled:* with the reason when it cannot run. A scheduled run has no issue or pull request, so a workflow whose prompt reads `${{ github.* }}` runs on events only.

About events:

- `poimen-server` asks GitHub every 5 minutes with your `gh` login. Nothing from before you switched the workflow on starts a run, and events older than 12 hours are dropped.
- Only an event of a user with write access to the repository starts a run; `on.roles` can narrow this. Events of bots start none.
- The run reads the text of the issue, pull request or comment.
- Events that arrive while a run is going are skipped, as are those over the [limit of runs per day](/guide/settings#tasks-and-schedules). Skipped and failed runs go to the notification center.
- What polling cannot see does not start a run: edits, new commits, and filters such as `branches`. A trigger that poimen cannot apply as written, for example one with `on.stop-after`, is off and the row says why.

A triggered run has limited tools: it reads files and writes only inside its directory, without a shell, network or MCP tools. The exception is the safe-output tools of the workflow. It also runs in the [agent sandbox](/guide/sandbox#triggered-github-workflows) profile `worktree`, unless you set another one.

Nobody watches a triggered run, so its safe outputs wait. The Runs view lists it under [Safe outputs](/guide/runs#safe-outputs) and the notification center says how many items are to approve; a click opens the dialog. Items not approved within 7 days after the run ended are discarded. They survive a restart of `poimen-server`; a preview whose stored file cannot be read is shown as *lost*.

## Running on GitHub

These three actions work from a space on this computer, not from a space of a [remote machine](/guide/remote-machines). Each asks first:

- **Run on GitHub** starts the compiled workflow on GitHub Actions, on the default branch, with the inputs you gave. The confirmation *Run on GitHub?* says that the run may cost money: GitHub Actions minutes and the API account of its engine. The start is notified, with a link to the run.
- **Try in a scratch repository** runs the workflow with `gh aw trial`. The trial repository is created or reused in your own GitHub account, and it stays there after the trial. The confirmation *Try in a scratch repository?* says so, and that the trial may cost money. From an issue or a pull request, the agent action menu offers *Try … in a scratch repository…* as well. When the trial ends without an error, its result file opens.
- **Cancel run** stops a cloud run that is still running or queued, in the Runs view. The confirmation *Cancel run?* says that minutes and API usage up to then may still cost money; *Keep running* leaves the run going.

## Cloud runs

The Runs view has a *Cloud runs* section, marked experimental. It lists the gh-aw runs on GitHub Actions of each repository with a space: workflow, state, trigger, actor, engine, start and duration, with *Open run*. With the `gh aw` extension it also shows tokens, cost and the items the run created. The agent board and the notifications show the same runs; see [Runs](/guide/runs) and [Agent board and chat](/guide/agent-board).

## When something goes wrong

| What you see | Cause | What to do |
| --- | --- | --- |
| *not compiled: run `gh aw compile` and push* on Run on GitHub | The workflow has no `.lock.yml` next to it. | Run `gh aw compile` in the repository, commit the lock file and push. |
| *Install the gh aw extension: gh extension install github/gh-aw* after Run on GitHub or Try, or the same line under *Cloud runs* | The `gh aw` extension is missing. | Run `gh extension install github/gh-aw`. |
| The run does not start, or the pane shows it refused, and names the harness | The engine of the workflow (for example `copilot`) has no harness set up. poimen does not pick another engine. | Set up the harness the workflow names, then run it again. |
| *Not scheduled:* with *off until you switch it on*, or *it also runs on GitHub (compiled lock file)…* | A workflow is off until you switch it on. | Tick **Schedule on/off**. |
| The row is marked *Invalid* and the run does not start | The frontmatter uses `steps`, `jobs`, `container` or `services`, or an `imports` or `skills` entry that is not pinned to a commit SHA. The run names the key. | Remove the key, or pin the reference to a commit SHA, in the repository. |
