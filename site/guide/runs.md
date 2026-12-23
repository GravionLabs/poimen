# Runs

The Runs item of the activity bar shows the agent runs of the repositories behind your spaces: deliver loops that work through a milestone, and any other tool that writes agent events. poimen only reads them here; the only runs it writes are those of the [MCP tools](/guide/mcp) `record_run` and `report_done`, and the **Sandbox: …** runs of the hosts the [agent sandbox](/guide/sandbox#refused-hosts) refused (experimental), where **Allow this host** adds one to your list.

<Screenshot src="runs-dark.png" light="runs-light.png" alt="The Runs view: a milestone with its progress, the run working on issue 1109 and a gate that needs you" caption="The Runs view: the milestone, the running loop with its current task and what needs you (demo data)." />

## Where runs come from

A run is a file `<run>.jsonl` in the format of [agent-events](https://github.com/GravionLabs/agent-events) in the **event directory** of your user: `AGENT_EVENTS_DIR` when set, else `%LOCALAPPDATA%\agent-events` on Windows and `$XDG_STATE_HOME/agent-events` or `~/.local/state/agent-events` elsewhere. Every terminal poimen starts gets `AGENT_EVENTS_DIR`. A run shows with the repository its `origin` names (the one it was started in); the older `<repository>/.agents/events` is still read for now. poimen follows these files without polling, so a change shows within a second, and never writes them. Runs of a remote machine arrive through its server.

To drive several repositories at once, see [Objective runs](/guide/objective-runs).

## The view

- **Milestones** at the top shows each milestone with GitHub's closed and total counts and, opened, its issues as a tree of their sub-issues, of any depth, in states: done, needs you, in progress, blocked and next.
- **Running now** lists runs that are working: the subject, the current task with its step, how long ago the last event was and *Focus terminal*.
- **Needs you** lists the gates a run waits on for a human.
- **History** groups finished runs by subject, newest first. Expanding a group shows a timeline: outcome, pull requests, what was skipped or left open, tokens per run and the events.

Runs are grouped by subject (repository, kind and id), because a deliver loop starts a new run after every stop; a run without a subject is a group of its own. A group head shows the state of its newest run (*running, updated 2 min ago*, *finished 12 min ago*, *failed …* with the text). Each run of the timeline is one line: start and end, the outcome with its text, the pull requests, how many tasks were skipped, left open or wait for their merge, and what its success and info notes said (*PR opened*). A line expands to the run's tasks (open while it runs, *left open* once it ended, *waiting for merge* with the pull request), its warnings and needs-you notes, the finished tasks per outcome, its links and its events; a task a later run took up shows only there.

- Colors follow the tone the writer set, never the outcome or the text: a failed run with a neutral tone is no error.
- A run that is `running` but not updated for over an hour, and an abandoned run, is stale.
- `Up` and `Down` move over groups and lines, `Enter` expands, `Escape` collapses; what you expanded is remembered.
- Links open in the browser (GitHub links only).

### Stop a run and answer it

A run that says which commands it accepts has controls on its row, also for a run on a [remote machine](/guide/remote-machines) while that is connected. **Stop after this task** and **Stop now** (behind a confirmation) ask the run to stop. An open item under **Needs you** that takes an answer has an **Answer** field, with its choices if it offers some. The run decides what to do; the line below the control shows whether it accepted.

*Deliver milestone* on a milestone group opens a dialog that starts one of your runners for the milestone. The same dialog opens from the command palette (*Deliver milestone…*, a picker of the open milestones of the active repository) and from *Deliver…* in the row menu of the issues tree (for the marked issues, else the row's issue).

A **runner** is a program that works through issues or a milestone. poimen has none built in: you list yours under [`runners`](/guide/settings#runners) in your `config.json`, for example `deliver-loop` of the GravionLabs skills.

Under *Start with* the dialog offers the runners that take the target. It shows the target (the title of the milestone, or the issue numbers), the switch *Keep watching* for a runner with `watchArgs` (off by default; on, it adds them, and the runner then waits for more work until you stop it), the base branch (`deliver.base` in `.agents/config.json`, else `release/next` when it exists, else the default branch) and the command line. *Start loop* types exactly that command line into a new tab named `deliver <target>` in the repository's space. poimen only launches it: the runner starts its agent sessions itself, and poimen never starts one on its own, on a timer or again after it ended.

- Without a runner that takes the target the dialog offers only *Agent with prompt* (below). When the program of a runner is not installed or not on your `PATH`, the dialog says so with the `missingHint` of its entry and does not start it.
- The runner gets the whole title of the milestone as one argument, such as `'M016 (0.34.0)'`. A title with a control character is refused, and so is one that a Windows batch file (`.cmd`, `.bat`) would read as a command.
- Give the agent sessions of `deliver-loop` a GitHub App: without one every session uses your login and shares its 5 000 requests per hour, which several loops started from poimen can exhaust; the [machine setup guide](https://gravionlabs.github.io/skills/guides/machine-setup) shows the steps.
- A project that is not trusted yet asks you to review and trust it first, because a runner can run code that lives in the repository.
- While a run is running for the repository (or a runner you just started has not written its run yet) a second start is refused with *Show run*. This works for every runner that [writes agent events](#report-your-own-runs); one that writes none blocks the next start until its terminal is closed.
- Only spaces on this Mac: a space on a machine has no such action.

### Agent with prompt

Under *Start with*, *Agent with prompt* starts one agent for the whole target with a prompt of your own, without any skill. It takes the prompt, a harness and model (default: the default harness) and where the agent runs: the repository root or a worktree (for issues the task worktree of the first one, for a milestone a worktree on a branch named after its title, `deliver/m016-0-34-0` for *M016 (0.34.0)*, from the base branch).

- Placeholders: `{repo}`, `{base}` and, for issues, `{nrs}` (all numbers, separated by spaces) or, for a milestone, `{milestone}`. Any other one is shown as an error before the start. They expand into one argument of the program, never through a shell.
- *Preset* fills the prompt from an [agent action](/guide/github#agent-actions) that fits: `on: "issue"` with `batch: "once"` and a matching `when` for issues, `on: "milestone"` for a milestone.
- The started agent shows its run badge on the rows of the issues. It appears in the Runs view only if it records a run itself (`record_run` of `poimen mcp`).
- The values you last started with are remembered per repository on this Mac.

## Cloud runs (experimental)

For each repository that has a space on this computer, the Runs view also lists the runs of its [GitHub Agentic Workflows](https://github.github.com/gh-aw/) on GitHub Actions, marked *cloud*, whoever or whatever started them. This is experimental in 1.0: it may change in a later version. See [GitHub Agentic Workflows](/guide/agentic-workflows) for the workflows and how to cancel one.

A workflow counts when `.github/workflows/<name>.md` has a compiled `<name>.lock.yml` next to it; other Actions workflows are not read. Each run shows its workflow, trigger (event), actor, engine, state, start and duration, and *Open run* opens it on GitHub. A finished run also shows its tokens and cost (AI credits) when gh-aw reports them and links to the issues, comments and pull requests it created; a staged run (`staged: true`) shows what it would have written instead.

- The runs of each workflow that started in the last 30 days are read (at most 500 a workflow). A period chooser above a repository's runs (24 hours, 7 days or 30 days; 7 days by default) lists those runs and sums their tokens and AI credits per workflow; a run without a reported cost is counted as a run and named "without cost data", not as 0. They are read every 60 seconds while the app runs, also with the view closed; *Cloud run interval* on the Agents page of the settings (`runs.cloudPollSeconds`, at least 30) changes it. The reads go through `gh` and count against your GitHub rate limit.
- Tokens, cost and safe outputs need the gh-aw extension (`gh extension install github/gh-aw`); without it the runs are listed without them. The details of a finished run are read once, a few runs at a time, so they can take some polls to appear.
- poimen only reads: cloud runs are not agent events, nothing is written to GitHub or `run.events`, and turning GravionLabs Deliver off does not hide them. Spaces of remote machines are not read.

## Report your own runs

A script or loop that is not one of the GravionLabs skills shows in the Runs view when it writes agent events. The format is public: the [agent-events](https://github.com/GravionLabs/agent-events/tree/v0.4.0) spec at tag `v0.4.0`, whose run state is described by its [run-state schema](https://github.com/GravionLabs/agent-events/blob/v0.4.0/schema/v0/run-state.schema.json). poimen reads version `"v": 1` only; a line of another version is skipped and reported.

- **Where**: write `<run>.jsonl`, one run per file, one JSON object per line with `seq` counting from 1, into the event directory: `AGENT_EVENTS_DIR` when set, else the default described above. A terminal poimen starts already has `AGENT_EVENTS_DIR` set.
- **Which pane**: a run started in a poimen terminal is linked to it by `host["poimen.terminal"]` of its `run.started`, taken from `POIMEN_TERMINAL_ID`, which poimen sets in that terminal. A run written outside a poimen terminal has no such link.
- **Without files**: an agent that cannot write files records its state with the [`record_run`](/guide/mcp) MCP tool.

This example writes a run with one task that succeeded. It is [`scripts/examples/write-run.sh`](https://github.com/GravionLabs/poimen/blob/main/scripts/examples/write-run.sh); run it with a new run id:

```sh
scripts/examples/write-run.sh my-run-1
```

Its output is the four lines of `run.started`, `task.started`, `task.finished` and `run.finished`, with `"tone"` set to `neutral` or `success`. The tone sets the color only, never the outcome.

## Scheduled runs

**Scheduled runs** lists the runs `poimen-server` started for your `schedules` ([Settings](/guide/settings#tasks-and-schedules)), marked *schedule*, newest first, with their outcome, exit code and *Show terminal* while the terminal exists. Failed and skipped scheduled runs also go to the notification center, including those from while the app was closed: one entry per failed run, and one per schedule and reason for skips, with a count. There is no toast.

## Safe outputs

**Safe outputs** lists the [gh-aw workflow](/guide/agentic-workflows#schedules-and-github-events) runs started by a schedule or a GitHub event whose safe outputs wait for your approval: the workflow, its directory, how many items are to approve, and *Review* once the run has ended. A preview not approved within 7 days is shown as *expired*, one that cannot be read as *lost*; nothing was written for either.

## Status bar and notifications

The status bar shows `▶ M5 7/19` per running loop (`▶ 2 runs` for several; a click opens the tab) and turns into a warning (`⚠`) when an item is blocked, paused or needs you, or a run failed. Attentions of runs also appear in the notification center. A run linked to a terminal keeps its pane `working` between turns, so the sidebar does not say `done` while the loop still works.
