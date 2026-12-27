# ADR 0040: Scripted runs, agent scripts, triggered runs and gh-aw

- Status: Accepted (owner decision 2026-12-27); "There is no sandbox" superseded in part by [ADR 0044](0044-sandbox-profiles-for-agent-processes.md) (sandbox profiles for agent processes)
- Date: 2026-12-17
- Amended: 2026-12-26 (#2581: the pull request watch; #2582: its prompt about failed checks; #2585: its prompts about conflicts and review comments); 2026-12-27 (#2667: a system clock that went back)
- Issues: #2144, #2217
- Supersedes: [ADR 0016](0016-poimen-hosts-the-sessions-of-scripted-runs.md)
- Supersedes: [ADR 0017](0017-script-environment-for-runs.md)
- Supersedes: [ADR 0019](0019-agent-scripts-format-and-runner.md)
- Supersedes: [ADR 0020](0020-triggered-runs-of-agent-scripts.md)
- Supersedes: [ADR 0036](0036-bots-and-polled-github-triggers.md)
- Supersedes: [ADR 0038](0038-github-agentic-workflows-in-poimen.md)
- Builds on: [ADR 0007](0007-plugin-system-with-sandboxed-worker-and-view-contexts.md)
- Builds on: [ADR 0008](0008-remote-machines-over-ssh.md)
- Builds on: [ADR 0012](0012-mcp-server-for-agent-sessions.md)
- Builds on: [ADR 0014](0014-hibernate-idle-agents.md)
- Builds on: [ADR 0018](0018-scoped-write-grant-and-lead-runs-for-orchestration.md)
- Builds on: [ADR 0034](0034-starts-in-another-space-without-asking-behind-a-setting.md)
- Not built: the typed SDK (`@poimen/sdk`); Feature #2149.

This ADR puts the decisions of the six superseded ADRs in one place and decides nothing new.

## Context

**The deliver loop and the host interface.**
The deliver loop of GravionLabs/skills is a TypeScript script that runs one agent session per PBI.
It started the harness as a child process, so the user saw no terminal, poimen knew nothing about the session and a crashed script left nothing to attach to.
The skills repository puts the loop behind a host interface (`LoopHost`, `DELIVER_HOST`).
The host module, the write tools of the MCP server and the CLI needed one operation with a defined result (ADR 0016).
ADR 0016 left open print mode and a place where scripts run.
ADR 0017 then decided that scripts stay processes of the caller.

**Nixe shares the format.**
An agent script is a saved, named agent call.
Nixe wants the same for notes, so the format and the runner are shared (ADR 0019).
That changed ADR 0017's "poimen stores and lists no scripts and has no registry" for agent scripts.

**The first agent started without a user action.**
ADR 0016 said "A run starts on request only.", and ADR 0017 said "No triggers, no schedules, no autostart. poimen adds no process that runs a script on its own."
ADR 0020 let a timer in `poimen-server` start agent scripts and the command task modes of `schedules[]`.
Nobody watches such a run, and what it reads can carry instructions (prompt injection).

**The bot home and gh-aw.**
ADR 0020 had no event trigger ("None in the first version"); ADR 0036 added two polled GitHub triggers for bots.
ADR 0038 reads GitHub Agentic Workflows (gh-aw) files as agent scripts, so a user can run such a workflow locally, see what it would write and see its cloud runs beside the local ones.

**Permissions.**
ADR 0016 asked per call for a start in another space and named a per-run grant as a later step.
ADR 0018 (the grant) and ADR 0034 (the setting) changed that.

**The source of Flow and Events.**
Which source the Flow tab and the Events tab show was decided only in the code and its tests.

## Decision

### The session operation

poimen offers one operation, **run a harness session in a pane and report its end**, in `poimen_client::agent`.
`poimen session run`, the host module of a script and the MCP tools are thin callers of it.

**The session is interactive.**
The agent starts in a new terminal, its prompt reaches it as the harness's `promptArgs` (else it is typed with `prompt_agent` once `SessionStart` is reported), and its state comes from the hook reports.
The session ends with the agent status `done`, `error` or `gone`, or a closed or exited terminal, as for `wait_agent`.
The result text is read afterwards with `read_agent` (`agent.transcript`).
A harness without hook reports is refused with that reason.
Print mode is how agent scripts run (below), not this operation.

**Input:** harness, model (optional), prompt, `cwd`, space (default: the space of `POIMEN_TERMINAL_ID`), run id (optional), environment variables (optional), tab name and placement (optional).
The harness command comes from the harness templates of the config, as argv, never through a shell.
The run id becomes `AGENT_EVENTS_RUN` in the terminal's environment.

**Records.**
The CLI prints one JSON object per line on stdout and nothing else; diagnostics go to stderr.

- `{"type":"started","terminal":"<id>","space":"<id>"}` once the terminal exists.
- `{"type":"status","status":"working|blocked|done|error|gone"}` for every change of the agent status.
  A `blocked` agent does not end the wait; the user answers it in the pane.
- `{"type":"ended","status":"done|error|gone","terminal":"<id>"}` once, as the last line.

The result text is not part of the records.

**Exit codes:**

|     Code | Meaning                                                                         |
| -------: | ------------------------------------------------------------------------------- |
|        0 | the session ended normally (`done`)                                             |
|        2 | usage error                                                                     |
|        3 | the start failed (no such harness or space, harness without hooks, spawn error) |
|        4 | the session ended with an error (`error` or `gone`)                             |
|        5 | the connection to the server was lost                                           |
|        6 | a permission was refused                                                        |
| 130, 143 | the wait was ended by SIGINT, SIGTERM                                           |

SIGINT or SIGTERM ends the wait and leaves the terminal running.
Only with `--close-on-end` does the command end the session with the harness's `exitInput` and close the terminal.

**Permissions.**
A session starts freely in the space of the calling terminal.
For any other space, the confirmation of [ADR 0012](0012-mcp-server-for-agent-sessions.md) applies as changed by the grant of [ADR 0018](0018-scoped-write-grant-and-lead-runs-for-orchestration.md) and the setting of [ADR 0034](0034-starts-in-another-space-without-asking-behind-a-setting.md).
The server checks the space id it resolved, not names the caller supplies; the check is enforced in the server and in `poimen-client`, not only in the CLI.
A project config that is not trusted contributes no harness templates.

**Pane.**
The session appears as a new terminal in the space, as an `editor` tab ([ADR 0010](0010-terminal-panel-for-shells-in-the-app.md)), named `<run id> <title>` (the PBI or the first words of the prompt).
The caller may set the name and the placement (`editor` or `panel`).
The terminal stays open after the session ends.
Hibernation ([ADR 0014](0014-hibernate-idle-agents.md)) may stop the idle agent of a `done` pane; the pane remains.

**Remote spaces.**
All requests go through `poimen-client`, so they work through `poimen-server stdio` ([ADR 0008](0008-remote-machines-over-ssh.md)); `cwd` is a path on that machine.

**Events.**
The script stays the writer of its run.
poimen writes no events for a scripted run, and its agent is not told to call `report_done`.

### Scripts that drive sessions

Scripts such as the deliver loop stay **Node processes that use a typed SDK over the server protocol**.
poimen embeds no engine and adds no script runner to `poimen-server`.
`poimen session run` is the language-neutral interface beneath the SDK.

- **`@poimen/sdk`** is a thin typed client (`runSession(request, onEvent)`, `readAgent`, `whoami`, the types of the records and exit codes).
  It has no logic beyond the wire shapes, so the Rust side stays the one place of the permission check.
  It transports over the JSON-line output of the `poimen` binary first; a direct socket client is a later step if the process spawn proves too costly.
  Where it is published and how it is versioned against `PROTOCOL_VERSION` is decided with the PBI that builds it.
- **Storage:** a script lives where its owner keeps it (a repository or the user's directory).
  poimen stores and lists none of these programs and has no registry.
- **Start:** by a person or by a program they started: a terminal, the **Start loop** dialog, a palette entry or a CI job.
  The only unattended start of such a program is a command task mode in `schedules[]` (see "Scheduler").
- **Trust:** a script from a repository is as trusted as that repository's project file, and poimen starts it only after the trust check the project file needs.
  It does not interpret the script.
  A script from the user's directory is the user's own code.
  A running script can do what the user's processes can do, except in poimen, where the permissions of the session operation apply.
  There is no sandbox.
- **Plugins and MCP:** a plugin ([ADR 0007](0007-plugin-system-with-sandboxed-worker-and-view-contexts.md)) extends the app in a sandbox; a script runs outside poimen with no UI contribution.
  A third-party script that must be sandboxed becomes a plugin.
  A plugin that needs to run a script starts it as a program through `process:spawn`.
  The MCP server is the interface for an agent; a script does not speak MCP.
  Both call the same operations in `poimen-client`.

### Agent scripts

An **agent script** is one call with a defined result: a prompt with a harness, a model, tools, inputs and an output target.
It has no control flow.
`commands[]`, task modes, scripts that drive sessions and plugins stay beside it.

**Format.**
One Markdown file per script: YAML frontmatter between `---` lines, then the prompt as the body.

| Key           | Type                                                   | Default                     |
| ------------- | ------------------------------------------------------ | --------------------------- |
| `format`      | integer                                                | `1`                         |
| `name`        | `[a-z0-9][a-z0-9-]*`, at most 64 characters            | the file name without `.md` |
| `description` | string                                                 | none                        |
| `harness`     | a harness id                                           | `claude`                    |
| `model`       | one model of the harness                               | the harness's default       |
| `tools`       | array of tool names of the harness                     | `[]` (no tools)             |
| `inputs`      | map of name to `{ description?, default?, required? }` | `{}`                        |
| `output`      | object: `target`, `path`                               | `{ target: show }`          |
| `timeout`     | a number with `s`, `m` or `h`, at most `2h`            | `10m`                       |
| `triggers`    | array, see "Triggers"                                  | `[]`                        |

- An input is required when it has no `default`, unless `required` says otherwise.
  Its name is `[a-z][a-z0-9_]*` and is not a built-in variable.
- `tools` is the whole permission of a script: the listed tools are the only ones that exist and run without a prompt, every other tool is denied.
  There is no key for the permission mode and no way to skip the permission checks.
  An entry is a tool name (`Read`) or a rule in the harness's syntax (`Bash(git status)`); tool names are not translated between harnesses.
- The repository of the runner keeps the JSON Schema of the frontmatter (`agent-script.schema.json`), versioned with `format`.
- An invalid script is listed with file, key and reason and never runs; the other scripts of the directory load.
  Invalid is: a key with an invalid value (no fallback to a default), no frontmatter, frontmatter that is not YAML, an empty body, an unknown `format`, and two scripts of one directory with the same `name` (both).
  An unknown key is kept with a warning.

**Variables.**
`{file}` (the file the run is started on), `{selection}` (the selected text in it), `{dir}` (the working directory) and `{<input>}` (the host asks at start, the CLI takes `--input k=v`); `{{` and `}}` are literal braces.
A variable the host cannot give and a missing required input are errors before the harness starts; an unknown placeholder makes the script invalid.
Expansion is one pass, and the prompt is one argv element, never through a shell.
The expanded prompt is at most 256 KiB.
Values are data inside the prompt and are not marked up, so a script that reads text of others must expect prompt injection and keep `tools` small.

**Output.**
A run returns `{ status, exitCode, durationMs, text, changedFiles }`.

- `status`: `ok`; `error` (the harness exited non-zero or was ended by a signal the runner did not send); `failed` (the harness could not be started); `timeout`; `cancelled` (a signal or the host); `refused` (not started by the runner: invalid script, unknown name, missing input or variable, prompt over the limit, the script already running, a trust hash that does not match, a harness without `toolsArgs` or `isolateArgs`).
- A failed output target after an `ok` harness gives `error` with `outputError`, and `text` stays set.
- `exitCode` is absent when the harness did not start.
- `changedFiles` (git working trees only) are the modified or untracked paths at the end whose content differs from the start.
  It reports and does not prove that the agent made the change.

Targets apply only when `status` is `ok`.
A target the host does not offer falls back to `show` with a note.
A `path` that leaves `{dir}` makes the script invalid.

| Target    | Effect                                                      | poimen | Nixe | CLI |
| --------- | ----------------------------------------------------------- | ------ | ---- | --- |
| `show`    | the host shows `text`                                       | yes    | yes  | yes |
| `file`    | `text` is written to `path`; an existing file is an error   | yes    | yes  | yes |
| `append`  | `text` is appended to `path`, which is created when missing | yes    | yes  | yes |
| `replace` | `text` replaces `{selection}` in `{file}`                   | later  | yes  | no  |

**Runner.**
A Rust crate and CLI in its own repository, **GravionLabs/agent-scripts**, used by poimen and Nixe.

- CLI: `agent-scripts run <path|name> [--dir] [--input k=v]… [--file] [--selection|--selection-file] [--expect-sha256] [--json]`, `agent-scripts list [<dir>]`, `agent-scripts validate <path>`.
  Exit codes: 0 `ok`, 2 usage error, 3 `failed`, 4 `error`, 5 `timeout`, 6 every other `refused`, 130 and 143 `cancelled`.
- Versioning: semver of the crate; the `format` key versions the files.
  A runner reads every `format` it knows; a breaking change is a new `format` number.
- poimen depends on the crate as a git dependency pinned to a tag and ships the binary of that tag next to `poimen-server`, also in the SSH server archive.
- The runner writes one agent-events run per script run when it runs in a git working tree.

**Print mode.**
The runner calls the harness headless: prompt as an argument, answer on stdout, exit code as the end.
It needs no `poimen-server` and no hooks, so Nixe, cron and CI can run a script; nobody can answer the agent.

- Built-in harness definitions for `claude` and `copilot` have `command`, `modelArgs`, `printArgs`, `toolsArgs` (the tools that exist: the names before any `(`) and `allowToolArgs` (one per entry, as written).
  The runner's user config replaces a built-in by id; definitions a host passes win.
  An empty `tools` passes the harness's form of "no tools".
- `isolateArgs` keeps the harness from reading allow rules, permission modes and hooks of the repository (`--setting-sources user` for claude).
  The user's own harness settings apply.
- A harness without `toolsArgs` or `isolateArgs` cannot run a script.
- Argv: `command`, `isolateArgs`, `modelArgs`, `toolsArgs`, `allowToolArgs`, `printArgs`, per element, never through a shell.
- At the `timeout` the runner ends the process tree (SIGTERM, SIGKILL after 5 s; a job object on Windows).
- One run of a script at a time, by an OS file lock keyed by the hash of its path.
- The harness runs with the user's login; the runner has no API key.

**poimen as a host.**
A run started from the app runs in a new terminal pane of the space, placement `panel`, named after the script: `agent-scripts run <path> --expect-sha256 <hash> --dir <space dir>`.
The user can end it with Ctrl-C, the pane stays after the run, and the run shows in Runs.
On a remote space it runs on that machine through the server there.

**Storage and trust.**

- Project scripts: `.agents/scripts/*.md` in the repository root, one level.
  User scripts: `scripts/*.md` in the runner's user config directory.
  A project script replaces the user script of the same name; both are listed with their source.
  The runner takes any directory; Nixe names its vault folder in its own ADR.
- poimen lists these scripts and edits them in the app.
- A host runs a project script only while the SHA-256 of its content equals the hash the user trusted, stored as `trustedScripts` in the user `config.json` (repository root, relative path, hash).
  A new or changed script asks again, and the dialog shows frontmatter and prompt of the same read whose hash it stores.
  The runner reads the file once and refuses another hash (`--expect-sha256`).
- A project script the app saved is trusted with the hash of the bytes the app wrote.
- Trust of the project file and trust of a script are independent.
  User scripts need none.
- The CLI checks no trust: who types `agent-scripts run` runs that file on purpose.

### Scheduler

One scheduler in `poimen-server` serves agent scripts and the command task modes the user lists in `schedules[]` of the user config (the user's own program, not an agent script).
Only these, and the GitHub triggers of bots, start something without a user action; a session of a scripted run starts on request only.
The sessions a scheduled program starts keep the permissions of the session operation.
A `schedules` key of a project file starts nothing.
There is no service, autostart entry or scheduled task of the operating system.
Scripts and bots run only in the desktop apps, never on iOS.

- **Definition:** a cron expression of five fields and an IANA time zone, both required.
  A local time that daylight saving skips fires at the first minute after the gap; a repeated one fires once.
- **Which scripts:** project scripts of a trusted hash with the schedule consent.
  A changed or untrusted file does not run and shows as waiting for trust; removing or untrusting a script removes its schedule.
  The `triggers` of a user script are not registered, and the list says so.
- **Registration:** `server.json` keeps repository, file and trusted hash.
  At every due time the server reads the schedule from the file again and runs it with `--expect-sha256`.
- **Clock:** wall clock, so sleep counts as downtime.
  A handled due time is persisted before the run starts and is never handled again, also when the clock goes back by 5 minutes or less.
  When the handled time is more than 5 minutes after the clock (it was ahead and was corrected), it is set back to now: nothing is caught up, and the next due time after now starts, also one that ran while the clock was ahead.
  A new schedule counts from its registration.
- **Missed runs:** after downtime a schedule runs **once**, at the first server start or wake, when the newest missed time is at most **12 hours** old; otherwise it is skipped and recorded.
- **No autostart:** `poimen-server` is not started at login; it keeps running after the app window closes, and schedules fire while it runs.
- **No overlap:** a script or schedule never has two runs at once; a due time during a run is skipped and recorded, not queued.
- **Where:** a script runs as in "poimen as a host" with the repository root as `{dir}`.
  Without a space the server creates one: with the user's layout for a command mode, with only the terminal of the run for a script.
  A script with a required input without a default, or one that uses `{file}` or `{selection}`, is not scheduled, and the list shows why.
- **Results:** the server reads the status of a script run from the exit code of the runner.
  A command mode is started as the process of the new terminal; its exit code is its result.
  The server keeps that run in `server.json` and the Runs view lists it with the trigger "schedule"; poimen writes no agent-events for it.
  The ended terminal stays in its tab until the user closes it; like every exited terminal it is not kept across a server restart.
  A run that ends while no server runs is reported to the next server by its host; without the host, the history rule of [ADR 0015](0015-terminal-history-log-on-disk.md) applies.

**Remote machines.**
The **local** server holds the schedule of a script in a remote space; the remote server stores none and has no timer for scripts.
The app reads the scripts over the connection and, when the user trusted them (per machine and repository), registers them with the local server.
At the due time the local server announces it to one client, which starts the run on the remote server with the trusted hash and the limits of a triggered run, and reports start and end.
While no desktop app is connected, the due time stays pending and is caught up once on the next connect within the grace time.
A run whose end the app did not see is read again after the reconnect.

### Triggers

| Trigger         | Entry                                                               | For                              |
| --------------- | ------------------------------------------------------------------- | -------------------------------- |
| cron            | `{ schedule: "<cron>", timezone: "<tz>" }`                          | scripts (and command task modes) |
| `ci_failed`     | `{ github: "owner/repo", event: "ci_failed" }`                      | bots                             |
| `issue_labeled` | `{ github: "owner/repo", event: "issue_labeled", label: "<name>" }` | bots                             |

An invalid entry makes the script invalid.
`ci_failed` is a workflow run that completed with `failure` on a branch of the repository itself, **never of a fork**.
A workflow that outsiders can start on such a branch still counts.
`issue_labeled` needs triage rights to cause, except for a label that an issue form, template or workflow applies on its own; the user picks a label that nothing applies.

The local `poimen-server` learns of GitHub events by **polling with `gh`** under the user's login, every 5 minutes; poimen handles no token.
Without a consented GitHub trigger `gh` is never called.
The first poll only records the newest event.
A missing `gh`, no login, no network or a rate limit starts nothing and lengthens the wait.

**Excluded:** webhooks (they need an open port or a hosted relay), a file watch (a bot writes into its own home) and, for scripts and bots, comment events (anyone who can comment could start an agent at will).

**Event triggers of gh-aw workflows** (`slash_command`, `label_command`, `issues`, `pull_request`) are polled the same way, comments included, while the user has switched the workflow on.
Only an event whose author or actor (for an assignment the assigner) is no bot and has write access to the repository starts a run; `on.roles` narrows that, never widens it.

### Limits and consent

- **Schedule consent:** the trust dialog of a script with `triggers` shows the frontmatter, names the GitHub triggers and says that the script then runs without a user action, also while the app is closed, with limited tools.
  Only a hash trusted with that statement is registered, stored as `{ "sha256": <hash>, "schedule": true }` (a plain hash string is trust without it).
  A changed file asks again; there is no confirmation per run.
- **Runs per day:** at most **24** triggered runs per script in 24 hours, over all its triggers; the user may set `triggers.maxRunsPerDay` (1 to 96).
  Every start counts, manual runs do not.
- **Global pause:** `triggers.paused` in the user `config.json`.
  Nothing starts on any machine, due times are not caught up, a running run is not ended.
- One schedule can be switched off in the app; this is stored in the user's settings.
- Runs per day and the pause also apply to command task modes; a project file or a script cannot set or raise them.
- `timeout` of the script bounds a run.

### Tools of a triggered run

**Every triggered run counts as exposed** to prompt injection.
It gets **read tools and writes inside its working directory only: no shell, no writes outside**, even when the script lists them.
Manual runs keep the listed tools.

- The effective tools are the **intersection** of the script's `tools` and a fixed list per harness; a trigger never adds a tool.
  For `claude`: `Read`, `Grep`, `Glob`, `Edit`, `Write`.
  Shell, subagents, every MCP tool and network tools are dropped.
  The `copilot` list is fixed when its tool names are verified; until then a copilot script is not scheduled.
- Read and write rules are limited to `{dir}` after symlinks are resolved.
  Writes are denied, at any depth and without regard to case, to every path with a component `.git`, `.agents`, `.claude`, `.poimen`, `.vscode`, `.github`, `.husky`, `.envrc`, `.mcp.json`, `CLAUDE.md`, `CLAUDE.local.md` or `AGENTS.md`; the same holds for the `path` of an output target.
  A run whose `{dir}` is the home directory or contains the user configuration of poimen, the runner or the harness is refused.
  A rule that cannot be proven to be inside these bounds is dropped.
- No harness settings of the user or the repository widen this: no hooks, plugins, allow rules or additional directories, and no MCP server is started.
- **The one exception** (owner decision, 2026-12-18): a triggered run of a gh-aw workflow with `safe-outputs` gets the preview-only `safeoutputs` server of a local run ([ADR 0038](0038-github-agentic-workflows-in-poimen.md)) and its declared tools, with the same checks and limits.
  No other MCP server or tool is added.
  The server writes nothing to GitHub: each item waits for the user's approval, and a preview not approved within 7 days after the run ended is discarded.
  `poimen-server` keeps the preview on disk, so it survives a restart of the server; a stored preview that cannot be read shows as lost and is never applied.
  `claude` then runs without `--safe-mode`, which would drop that server too; the other arguments of a triggered run stay, and memory files are switched off by environment variables.
- `git` commands of the runner in `{dir}` run without hooks, `fsmonitor` and other configured commands.
- The runner enforces this when the host marks a run as triggered; a harness for which it cannot guarantee the limits refuses the run.
- Dropped tools are named in the run and the script list.
- Command task modes in `schedules[]` are not under these tool limits: they run the user's own program with the user's rights.

**A run cannot ask.**
The runner tells the agent to mark a needed decision of the user in a last line.
A run with that marker, or with a denied tool call, ends with status `error` (`needs-decision` or the denied tool) and applies no output target; files already written stay.

**Visibility.**

- Runs view: every triggered run with the trigger "schedule" and the machine.
  A skipped due time has no run; it is recorded as the last result of the schedule.
- Scripts view and settings: each schedule with next run, last result, switch, global pause and the reason when it cannot run.
- A failed or skipped triggered run goes to the notification center, never a toast; the server keeps what no app has seen.
- While a schedule is active the status bar shows it with the next run; "Quit poimen and stop server" says that schedules stop with the server.

### Bots

A bot is a git repository of its own, the **bot home**: `SOUL.md` (identity, written by the user), `MEMORY.md` (what the bot keeps; it updates it), `inbox/` (the events that started or would have started a run; ignored by git) and one project agent script in `.agents/scripts/` whose prompt reads them first.

- A bot is no new kind of space, run or wire object: its home is a normal space, its script is trusted and consented to as every scheduled script, and its runs are triggered runs.
  It reports in the Runs view and the notification center.
  Bots are local only.
- A script in a repository with `SOUL.md` may use the GitHub triggers; it may use cron as any script.
- The events of one poll give one run.
  An event that arrives while the pause, the switch, the limit, a running run, the trust or the start gate ([ADR 0033](0033-limit-aware-pause-per-harness-account.md)) blocks is written to `inbox/`, recorded as skipped and not started later on its own.
- An event file holds identifiers, title, branch or label and URL: no bodies, comments or logs.
  Titles are untrusted text.
- A bot has no token limit of its own; `timeout` and the start gate bound its cost.
- poimen only reads from GitHub for a bot, and the run cannot write there.
- Injected text can end up in `MEMORY.md` or `SOUL.md` and so in every later run.
  The user reviews the bot home with git; a run cannot commit.

### Pull request watch

A space can have a watch on a pull request of the repository behind its `origin`.
Two decisions bind it:

- The owner decided on 2026-12-25 that the watch is built before the feature freeze of 1.0 ([ADR 0043](0043-stable-interfaces-with-1-0.md), amended for it).
- The watch runs in `poimen-server`, where the bot triggers already ask GitHub, so it works while the app is closed.

Its rules:

- It is polled with `gh` every 5 minutes.
- It is off by default: only the user's request switches it on for a space.
- It never watches a fork: a pull request whose head is in another repository ends the watch before anything else of it is used.
- It prompts with a fixed text.
  The server sends one when the pull request conflicts with its base branch and one when the checks of the head commit failed, each at most once per head commit, and one for new review comments and reviews.
- Unlike a bot, it prompts on comments, which others write.
  Only those of a person with access to the repository (owner, member, collaborator) or of a bot count, never those of the login of `gh`, and no text of them is typed.

### GitHub Agentic Workflows (gh-aw)

A gh-aw file is read as an agent script.

| gh-aw frontmatter                                      | Agent script run                                                                                                        |
| ------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------- |
| `engine` (`engine.id`), `engine.model`                 | harness and model; `engine: copilot` runs the Copilot harness                                                           |
| `tools`: bash allowlist, `github`, `edit`, `web-fetch` | the print-mode tool permission; each tool maps to the harness tools that do the same, one without equivalent is refused |
| `timeout-minutes`                                      | `timeout`                                                                                                               |
| `max-turns`                                            | a limit on the turns of the call, when the harness has one; else refused                                                |
| `on.workflow_dispatch.inputs`                          | the inputs of the script                                                                                                |
| the prompt body                                        | the prompt body                                                                                                         |

- **Refused**, naming the key: custom `steps`, `jobs`, `container`, `services`; `imports:` and `skills:` not pinned to a commit SHA, and remote imports that cannot be fetched with a pinned reference.
- **Ignored with a notice:** `network` (no local firewall), `permissions` (the user's `gh` login), `runs-on`.
- **Reader:** in GravionLabs/agent-scripts, shared with Nixe; poimen keeps no second parser.
- **Harness not set up:** an `engine: copilot` workflow does not start and says why; poimen picks no other engine.
- **Safe outputs:** poimen serves a local MCP server with the gh-aw safe-output tool names and arguments.
  A call writes nothing and adds an item to a preview list; the user approves each item on its own, never a whole run; an approved item is applied with `gh` under the user's login; a rejected item or a closed run writes nothing.
  A trusted workflow cannot skip the preview, and the same applies to a triggered run.
- **Trust:** a `trustedScripts` entry per file hash.
  A workflow with triggers (`on:` events or a schedule) needs this trust and the schedule consent before a trigger starts it.
- **`${{ github.* }}`:** the values come from the issue or pull request the user chose in the GitHub view; with none, the run is refused.
  `${{ secrets.* }}`, `${{ env.* }}`, `${{ steps.* }}` and other expressions are refused.
- **Cloud runs:** read with `gh` (`gh run list` for the `.lock.yml` workflows, `gh aw logs` and `gh aw audit` for one run).
  Polled while the app runs, only for repositories that have a space, so a failed run reaches the agent board and the notifications; the interval is a user setting (default 60 seconds).
  A finished run is cached by its run id and not read again.
  They are read-only entries of the Runs view, marked as cloud; they are not agent-events runs and are not written into `run.events`.
- **Not reproduced locally:** gh-aw's network firewall and threat detection; the app says so on each local run.
- **`act`:** running the compiled workflow with it is not planned: `act` rejects the unchanged `.lock.yml` and no flag fixes that (spike #1893, [finding](../agents/agents-and-hooks/gh-aw-act.md)).

### Which source Flow and Events show

Each rule is a case of `src/app/core/flow-source.spec.ts`.

1. A pane the user picked in Flow wins.
2. Else the active tab, when it is an agent pane: an agent reported by hook or by OSC 7501, or a script tab whose terminal runs an agent.
3. Else, for a shell tab: the agent of the space that was active last.
   The only agent of the space is followed; a space without agents gives none.
4. For the chosen pane, its own run (for example a script run with Claude inside) wins over its agent.
   A running run is not replaced by a later status change of the agent.
   After the run ended, a later status change of the agent switches Flow back to the agent.
5. A pane without a run of its own shows the agent flow of its current session id.
   A new session id after `/clear` shows the new session, and a pane that has not reported a session shows none.
6. Events shows the runs of the space's repository.
   With two runs in one repository, a run the user picked stays shown, also when it has finished.
   With a finished run and a newer running one and no pick, it shows the running one.

## Consequences

- One code path serves the CLI, the host module and the MCP server; the records, exit codes and `@poimen/sdk` are interfaces to keep stable.
- The server gains no engine; a script's reliability is its own, and the panes it started stay attachable after a crash.
- A `blocked` agent of a session waits for the user; the wait has no timeout of its own.
- One format and one runner serve poimen, Nixe, the command line, cron and CI, with a second release pipeline.
- poimen starts agents without a user action, and another person can cause one, within the limits above.
- The limits do not make the content safe: an injected run can still write wrong or hostile text into files that a later build or tool executes, so the user reviews the changes.
- A triggered script cannot comment, run tests or push, and a bot cannot answer on GitHub.
- Nothing runs or is polled while the server does not run.
- A local gh-aw run is less safe than in the cloud; the preview and the refusals keep it bounded.

## Alternatives

- Print mode, or both modes, for the session operation: the user could not answer a blocked agent; two code paths.
- An engine in `poimen-server`: enlarges the process that owns every terminal; a sandbox is the job of plugins. Revisit when scripts must run on machines without Node and the CLI is not enough.
- Only the CLI: every script would repeat the parsing.
- Interactive sessions for agent scripts: Nixe, cron and CI could not run them.
- The runner inside poimen or once per app: tied releases, or two implementations that drift.
- Start the server at login or use the scheduler of the operating system: persistence outside poimen's control.
- Replay every missed run: a burst of agents on outdated state.
- The script's own tool list, or an opt-out, for triggered runs: a trusted script with a shell would run injected commands unwatched.
- A bot as a new kind of object, or memory outside git: a second trust and run model; nothing would show what changed.
- A hosted event connector, or a token limit per bot: a service to run and trust; the start gate already watches the account.
- A container that copies gh-aw's firewall, or writes without preview for a trusted workflow: partial and costly, or unseen writes.
