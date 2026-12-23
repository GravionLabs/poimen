# Agent scripts

An agent script is a Markdown file that describes one headless agent run: the harness and model, the tools it may use, its inputs, where the output goes and a timeout in the frontmatter, and the prompt below.

The frontmatter may name `sandbox: none`, `worktree` or `offline` (experimental), the [sandbox profile](/guide/sandbox) of the run. A script of a repository only makes your default profile stricter; a script of your own replaces it.

## The Scripts tab

*Scripts* in the activity bar lists the scripts of the focused space and your own:

- **Project scripts** in `.agents/scripts/*.md` of the repository.
- **User scripts** in `~/.config/agent-scripts/scripts/` (Windows: `%APPDATA%\agent-scripts\scripts\`).

A project script replaces a user script with the same name. A script the tab cannot accept is marked *Invalid* with the reason.

<Screenshot src="scripts-dark.png" light="scripts-light.png" alt="The Scripts tab with three project scripts, one marked not trusted and one invalid and changed, and two user scripts, one of them hidden by a project script" caption="The Scripts tab: project scripts and user scripts with their state (demo data)." />

*New script* creates one from a template. A click on a title opens the editor: a form for the settings, or *Advanced* for the raw text. Saving checks the script and shows errors next to the field. If the file changed on disk meanwhile, you choose *Reload* or *Keep mine*.

On a [remote space](/guide/remote-machines) the tab lists the project scripts that the machine's server reads, read-only, and they run on that machine. User scripts are not listed there.

The gh-aw workflows of `.github/workflows/` are listed here too, with a *gh-aw* tag. They run locally and on GitHub; see [GitHub Agentic Workflows](/guide/agentic-workflows).

## Trust

A project script comes from the repository, so each one is trusted by its content: *Not trusted* and *Changed* mark scripts that are not trusted as they are now. Saving a project script in poimen trusts what you saved. User scripts need no trust.

## Bots

A bot is a standing agent with a home of its own: a git repository with a script that runs on a schedule.
*New bot…* in the Scripts tab or the command palette asks for a name, a parent directory (`~/poimen-bots` by default), a schedule (cron and time zone) and one paragraph that says who the bot is. The dialog shows the directory before it creates it:

- `SOUL.md`: the identity you wrote.
- `MEMORY.md`: what the bot keeps between runs. The bot updates it.
- `inbox/`: events for the bot, ignored by git.
- `.agents/scripts/<name>.md`: the script, with `claude` and the tools `Read`, `Grep`, `Glob`, `Edit` and `Write`.

The bot home then opens as a space, and the trust dialog asks whether the script may run on its schedule. Without your consent nothing is scheduled.
Nothing existing is overwritten, and a bot is local: it does not run on a remote machine.
To change a bot, edit its files; to remove it, switch off its schedule, close the space and delete the directory.

### GitHub triggers

A bot can also start when something happens in a GitHub repository. Add the triggers to its script and consent again:

```yaml
triggers:
  - github: owner/repo
    event: ci_failed
  - github: owner/repo
    event: issue_labeled
    label: bot
```

- `ci_failed`: a workflow run failed on a branch of the repository itself, never of a fork.
- `issue_labeled`: the label was added to an issue. Pick a label that no issue form or workflow adds on its own, else anyone who opens an issue starts your bot.

While `poimen-server` runs it asks GitHub every 5 minutes with your `gh` login. Nothing from before your consent starts a run. Each event becomes a file in `inbox/` (the newest 50 stay), and all new events together start one run.
The pause, the switch, the runs per day and a run that is still going hold as for a schedule: such an event waits in `inbox/` for the next run and starts none later.
When `gh` is missing or not logged in, or GitHub cannot be reached, the list shows the reason and poimen asks less often, at least every hour.

### What a bot remembers

Text a bot reads can end up in `MEMORY.md` and so in every later run, so look at it from time to time.

## Running a script

Click **Run** on its row in the Scripts tab, or pick the script in the command palette. A script with inputs asks for them first, and a project script that is not trusted asks you to trust it. The run starts in a new pane of the focused space, and the notification center reports how it ended. A button that cannot run says why.

From a shell, the release ships the `agent-scripts` command next to `poimen-server`:

```sh
agent-scripts list
agent-scripts run <name>
```

The command line does not check trust: read a project script before you run it.

### Script buttons in the toolbar

To run a script with one click, pin it: **Pin to toolbar** on its row in the Scripts tab, **Unpin** to remove it. The bar at the top of the window then has a button with the script's name, which runs it in the focused space as **Run** does. Pins are kept per repository, so the buttons follow the space you are in. Four scripts have a button of their own, the others are in the **+N** menu. A script that cannot run now has a disabled button, and hovering it says why. A pinned script that was removed or became invalid is listed under **Pinned scripts** in the Scripts tab, with **Unpin**. The list is `pinnedScripts` in your settings file.

## Schedules

A script can also start by itself at set times, run by `poimen-server` while the app is closed too:

```yaml
triggers:
  - schedule: "0 6 * * 1-5"
    timezone: Europe/Zurich
```

Both keys are required: a cron expression of five fields and an IANA time zone.

1. Consent in the trust dialog, with **Trust, schedule and run** or **Trust and schedule**. **Trust for manual runs only** schedules nothing; the row then says *Schedule needs consent* and has **Review schedule**. A changed script asks again.
2. The row shows the next run, how the last one ended and the switch **Schedule on/off**; **Settings > Workspace > Schedules** has the same switch. *Not scheduled:* names why a script does not run.

The limits of [`triggers`](/guide/settings#tasks-and-schedules) apply, and the Runs view lists the runs under [Scheduled runs](/guide/runs#scheduled-runs). For a script of a [remote space](/guide/remote-machines), this computer holds the schedule and starts the run on the machine: a due run starts only while the machine is connected.

## Tokens in the sidebar

Any tool inside a poimen terminal, a script, a loop or your own command, can show its state in the sidebar rows with **tokens**:

```sh
poimen-server report tokens [--terminal <id>] [--ttl <s>] [--source <s>] name=value ...
poimen-server report clear --source <s>
```

- A name has 1 to 32 ASCII letters, digits, `_` or `-`, and one call sets at most 16. `name=` with an empty value removes the token.
- `--ttl` makes the tokens of that call expire after that many seconds. `--source` (default `cli`) names who set them, and `report clear --source <s>` removes everything that source set.
- Without `--terminal` the command uses `POIMEN_TERMINAL_ID`, which every poimen terminal sets. Outside one, or with no server running, it does nothing and exits 0; only a usage error exits 2.
- A token shows as `$<name>` in `sidebar.rows`, for example `$step`, see [Settings](/guide/settings#explorer-and-sidebar).

For an agent without hooks, `poimen-server report agent --state working|blocked|idle --source <s> --agent <name>` sets its status.

## Example: clean up merged branches

A complete script that works on many repositories with a narrow tool list: <a href="/examples/scripts/cleanup-merged-branches.md" download>`cleanup-merged-branches.md`</a> (to `~/.config/agent-scripts/scripts/`) and the bash helper it runs, <a href="/examples/git-cleanup-merged" download>`git-cleanup-merged`</a>.

The frontmatter sets `harness: claude` and `model: sonnet`, and `tools` lists only `Bash(git-cleanup-merged:*)` and `Bash(git-cleanup-merged inspect:*)`.
The agent may run the helper and nothing else: no `git`, no `gh`, no `rm`, so the deletions are the helper's, and the helper's rules decide what goes.
`timeout: 45m` bounds a run over many repositories.

The inputs fill the prompt: `{mode}` defaults to `dry-run`, so a run only reports; `{root}` (default `~/Source`) is the folder that holds the clones, and `{org}` (default `your-org`, replace it with your GitHub organization) is whose remote branches are cleaned.
Set the inputs in the form or in the raw text; `mode: apply` is the only way to delete.

To install the helper, make it executable and put it on the `PATH`:

```sh
chmod +x git-cleanup-merged
mv git-cleanup-merged ~/.local/bin/
```

Its defaults come from the environment: `GIT_CLEANUP_ROOT`, `GIT_CLEANUP_ORG` and `GIT_CLEANUP_MIN_AGE_HOURS` (24) replace them.
Run it yourself first: `git-cleanup-merged` prints one line per decision (`DELETE` or `SKIP`, the kind, the repository, the branch or path, the SHA and the reason) and deletes nothing.

With `--apply` the `DELETE` lines are executed, and every deletion is written to a backup file, `<root>/cleanup-backup-<date>/deleted.tsv`, with its kind, repository, branch and SHA.
To restore a branch, use the SHA from the backup:

```sh
git branch <name> <sha>                                            # a local branch, in its repository
gh api repos/<owner>/<repo>/git/refs -f ref=refs/heads/<name> -f sha=<sha>   # a branch on GitHub
```

A worktree is restored from its branch the same way; the helper removes a worktree only when it is clean.

Limits of the helper:

- The check "a process runs in it" reads `/proc`, so it works on Linux only; on other systems the worktree check is not done.
- It needs `gh` logged in.
- Its remote phase makes many REST requests, one compare per branch; below 500 remaining requests it skips the remote phase and says so on standard error.
