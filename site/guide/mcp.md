# MCP server

`poimen mcp` is an [MCP](https://modelcontextprotocol.io) server for coding agents. With it, an agent running in poimen can look around (which spaces and terminals exist, what an agent is doing, what a terminal shows) and lead other agents: start them, prompt them, wait for them and collect their results.

It is part of the [console binary](/guide/console) and talks to the same `poimen-server` as the app. It runs over stdio (one JSON-RPC message per line) and ends when the agent closes it.

## Setup

### Registered with the hooks

When poimen installs an agent's hooks (the offer on the first start, **Settings > Backend > Server**, or `poimen integration install claude|copilot|gemini|codex|opencode`), it also registers the MCP server:

- **Claude Code**: `mcpServers.poimen` in `~/.claude.json` (user scope).
- **Copilot CLI**: `mcpServers.poimen` in `~/.copilot/mcp-config.json`, with all tools allowed.
- **Gemini CLI**: `mcpServers.poimen` in `~/.gemini/settings.json`, the file of its hooks. `trust` is not set, so Gemini CLI still confirms the tools. A file poimen cannot parse as JSON (for example one with comments) is not rewritten, and the command says so.
- **Codex CLI**: the table `[mcp_servers.poimen]` in `~/.codex/config.toml`, the file of its hooks. Its `env_vars` names `POIMEN_SOCKET`, `POIMEN_TERMINAL_ID` and `POIMEN_STATE_DIR`, which Codex CLI would otherwise not pass to the server, so it knows its terminal. Comments and everything else in the file stay, and no tool is approved for you. A file poimen cannot parse as TOML is not rewritten, and the command says so.
- **opencode**: `mcp.servers.poimen` in `~/.config/opencode/opencode.json` or `opencode.jsonc`, whichever exists (with neither, `opencode.json` is created). Comments, trailing commas and everything else stay, and a change that would lose a comment is not written. Nothing is written when both files exist, when the file cannot be parsed, or when it holds servers directly under `mcp` (the older shape of opencode); the command says which, and `status` shows `mcp: not installed`. The plugin with the hooks is installed all the same.

An agent reads its MCP config when it starts, so restart one that was already running. `poimen doctor` shows per agent whether the entry is there.

poimen only touches its own entry: an entry named `poimen` with another command or arguments is yours and stays as it is. The RC channel uses `poimen-rc`, so a pre-release runs next to the stable one without touching its entries.

The entry needs the `poimen` binary next to `poimen-server` or on the `PATH`; without it only the hooks are installed and the status says `mcp: unavailable`. **Settings > Backend > Server** shows the state per agent. `poimen integration uninstall claude|copilot|gemini|codex|opencode` removes the entry together with the hooks; any other MCP server in the file stays untouched.

### By hand

For another MCP client, register a stdio server with the console binary and the argument `mcp`:

```json
{
  "mcpServers": {
    "poimen": { "type": "stdio", "command": "/usr/bin/poimen", "args": ["mcp"] }
  }
}
```

The server finds the caller's terminal through `POIMEN_TERMINAL_ID`, which poimen sets in every terminal it starts. Outside a poimen terminal the read tools still work and `whoami` says `in_poimen: false`, but `start_agent`, `start_shell`, `stop_terminal`, `write_terminal` and `prompt_agent` are refused: there is no own space to write into.

## Tools

### Read tools

Read tools work on every space and never ask.

| Tool | Parameters | Returns |
| :-- | :-- | :-- |
| `whoami` | — | The terminal and space this agent runs in. The space of a multi-repo task also has `repos`: each repository with its worktree `path`, `branch` and `base`. |
| `list_spaces` | — | The spaces: id, name, directory, tab ids, and `repos` for a multi-repo task. |
| `list_terminals` | `space?` | The terminals, compact: id, space, name, state, agent kind and status, tokens. All spaces without `space`. |
| `get_terminal` | `terminal` | One terminal in full: where the status came from (`osc7501` or the hook), its times, title, progress, tone, hibernation, child records and the last 20 status changes. |
| `read_terminal` | `terminal`, `lines?` | The last lines (default 50, at most 500) of a terminal's screen and scrollback as plain text, and whether it still runs. Cut to 64 KiB with a note. Observes only. |
| `read_agent` | `terminal` | The last assistant message of the agent's transcript (Claude Code, Copilot CLI, Codex CLI) with the session id. |
| `wait_agent` | `terminal`, `timeout_s?` | Waits until the agent is done, blocked, in error or gone, or the timeout (default 300 s, at most 3600 s) passed. A wait on a scripted run (a terminal started with a command, without an agent status) ends when its process exits, with `gone` and the `exit_code` (absent when a signal killed it); on timeout its status is `running`. A wait covers the [verify](/guide/project-file#verify): it does not end on `done` while the verify of the reported result runs; on timeout it answers `done` with `timed_out: true`. Returns the status, the `dispatch` it waited for, the question of a blocked agent and its `report_done` report on that dispatch, with `verify` when the project's verify checks that report: `status` (`passed`, `failed`, `timed_out`, `running` or `returned`), `exit_code` (when there is one), `tail` (the last lines of the output) and `command`. Uses the server's events, no polling. |
| `wait_any` | `terminals?`, `runs?`, `timeout_s?` | Waits on several targets and returns at the first that needs you: an agent that is done, blocked, in error or gone, or a run (`{run, repository?}`) that is finished or needs you. A wait on a scripted run terminal (started with a command, without an agent status) ends when its process exits, with the `exit_code`; until then it is listed as `running`. A wait covers the [verify](/guide/project-file#verify): a `done` agent whose verify still runs does not fire until it ends, and is listed in `others` with `verify: "running"` (or `"returned"`). At least one target. Returns `fired` (the target, its status, the question of a blocked agent, the `report_done` report and `verify` beside it as for `wait_agent`, the outcome of a run), the state of the `others` and `timed_out`. A target already in such a state returns at once. Prefer it over `wait_agent` when you wait on more than one terminal or run, for example a scripted run per repository. Uses events and file watching, no polling. |
| `list_runs` | `repository?`, `repo?`, `status?`, `limit?`, `compact?` | The runs of all repositories in the [event directory](/guide/runs#where-runs-come-from), newest first (default 20), each with its `origin`. `repository` keeps those of the repository containing the directory (also its older `.agents/events`), `repo` those of `owner/repo`. `status` is `running`, `finished` or `needs-you`; `compact` drops the `finished` and `links` lists. |
| `limit_state` | `account?` | The usage limits per agent account: `agent`, `account`, `windows` (`window`, `utilization` 0 to 1, `resetsAt`, `readAt`) and `gated`: `true` when no new agent of the account starts (`gate` names the window and its reset), `false`, or `"unknown"` with `error` when there is no reading from the last 30 minutes. Ask before you start work or after a refused `start_agent`. `poimen limits --json` prints the same. |
| `list_repositories` | none | The git repositories poimen knows: those of your spaces (a linked worktree counts as its main checkout) and your trusted projects, each with the `path` of its main checkout, the `origin` URL, `owner/repo` when that remote is on GitHub, and the `spaces` on it. Use it to find the directory a repository name refers to. |
| `read_run` | `repository?`, `run?` | The recorded state of a lead run (see `record_run`): the run as the Runs view folds it, the newest plan, members, dependencies, grant, decisions and the lead terminal. Without `run` it reads your own open run, else lists the open lead runs of the repository so you can resume one. The record may lag: re-check terminals first. |
| `get_events` | `run`, `repository?`, `after?`, `type?`, `limit?` | The raw events of one run after a sequence number (default 100, at most 1000), and whether there are more. |

Where the server measures them (Linux and macOS), `list_terminals` and `get_terminal` add `memory_bytes` with `memory_kind` (`pss` or `rss`) and `cpu_percent`, `list_terminals` called with `space` adds the sums of that space as `totals`, and `get_terminal` also `processes`, `memory_peak` and `cpu_peak`. A key is absent, never zero, where there is no value.

Terminal output can hold secrets: `read_terminal` shows what the terminal shows, in any space.

### The orchestration skill

With `"mcp": {"skills": true}` in `config.json` (off by default), `poimen mcp` declares `resources` and the Skills extension (`io.modelcontextprotocol/skills`, `directoryRead: false`) and serves the skill `skill://poimen-orchestrate/SKILL.md`, the guide `poimen skills get poimen` prints.
`skills/list` lists it, `skills/get` returns its frontmatter and a manifest with the SHA-256 digest and size of each file, and `resources/read` serves the files.
The skill is compiled into the binary, so it matches the tools of the same version; no file of a project is served.
Any other URI is answered with `-32602`.

### Long calls and cancelling a wait

A call that can take long (`wait_agent`, `wait_any`, `request_grant` and the write tools) does not hold the connection: `ping`, other calls and event streams are answered while it runs, so answers can arrive in another order than the requests.
`notifications/cancelled` with the request id of a running `wait_agent` or `wait_any` ends it, and no answer is written for it.
It does not withdraw a confirmation or a grant request that waits for you.
Closing the input cancels the waits too.

### Long waits as tasks

A client that speaks MCP `2026-07-28` and declares the Tasks extension (`io.modelcontextprotocol/tasks` under `extensions` in the `io.modelcontextprotocol/clientCapabilities` of the request's `_meta`) gets a task handle at once from `wait_agent` and `wait_any`, instead of one call held open.
`server/discover` lists the extension.
The client polls `tasks/get` with the `taskId`: the status is `working` until the wait would have returned, then `completed` with the result the synchronous call gives (`result`, `timed_out` included).
What would be a tool error of the synchronous call (an unknown terminal, a bad argument, a lost server) makes the task `failed`, with the reason in `statusMessage`.
`tasks/cancel` answers the task as `cancelled` under a new `taskId`; polling that id keeps answering `cancelled`. It never ends a terminal and never sends input.

`poimen mcp` keeps no task store: the task id holds the tool, its arguments and the deadline, and every poll reads the state from `poimen-server`.
So a restarted `poimen mcp` still answers for a task.
A task id stays valid, and each poll answers the state at that poll: a `completed` wait of an agent that was prompted again before the deadline answers `working` again.
Without the extension both tools behave as before.

The same extension turns a question to you into a task: a write tool that needs a confirmation (in another space, for example) and `request_grant` return a task instead of holding the call until you answer in the app. The first `tasks/get` after your answer runs the tool on a yes; `tasks/cancel` withdraws the question. A group prompt stays one held call.

### Events

A client that speaks MCP `2026-07-28` can be told when an agent or a run changes, instead of calling `wait_any` or `get_events` in a loop.
`server/discover` lists the Events extension (`io.modelcontextprotocol/events`); `events/list` names the events:

| Event | Arguments | Payload | Delivery | Cursor |
| ----- | --------- | ------- | -------- | ------ |
| `terminal.status` | `terminals` or `space` | `terminal`, `status`, `text` (the question of a blocked agent), `report` (the `report_done` report of a done agent), `verify` (the check of that report, as for `wait_agent`; its `status` may still be `running`) | push | none: `cursor: null` means from now |
| `run.event` | `run`, `repository?`, `types?` | the agent-events record as written | push, poll | `<run>:<seq>` |
| `attention` | `space`, or `run` and `repository?` | `terminal`, `status`, `text` of a blocked agent in the space; or `run`, `task`, `text`, `reason`, `needsYou` of a run's attention | push; poll for a run | as its source |

- **Push** is `events/stream`: a request that stays open. `notifications/events/active` comes first, then `notifications/events/event` for each event and `notifications/events/heartbeat` (`heartbeatMs`, default 15 s), all with the request id in `_meta`. A client ends the stream with `notifications/cancelled`, or by closing the input.
- **Poll** is `events/poll` with `name`, `arguments`, `cursor` and `maxEvents?`. It answers `events`, `cursor`, `truncated`, `hasMore` and `nextPollMs`. Poll of a push-only event (`terminal.status`, `attention` of a space) is an error (`-32026`).
- **Webhook** (`events/subscribe`) is not offered: it needs an open port and a stored callback.
- **Cursors.** `run.event` and the run form of `attention` resume from `<run>:<seq>`; a `null` cursor starts from now. `truncated` is true when the run file no longer holds the record after the cursor (or the cursor is past its end): events were skipped. `terminal.status` has no history: the cursor is always `null`, a client that reconnects starts from now and reads `get_terminal` for what it missed.
- **Read-only.** A subscription needs no confirmation and works in any space, like the read tools. It never sends input to a terminal.
- An unknown event or run is `-32023`, bad arguments `-32602`.

The events come from the same sources as `wait_any`: the server's event subscription and the run files. The run files stay the truth.
`wait_any` stays for clients without the extension.

### Write tools

| Tool | Parameters | Does |
| :-- | :-- | :-- |
| `start_agent` | `harness`, `space?`, `model?`, `prompt?`, `name?`, `cwd?`, `worktree?`, `new_space?` | Starts a [harness](/guide/agents) (for example `claude`, `copilot`) in a new terminal, in your own space when `space` is absent. With `worktree: {issue, title?, mode?}` or `{branch}` it first creates the task worktree and opens the agent on it in a tab of its own (with `new_space`, in a new space); an existing worktree of that branch is reused unchanged, and a later agent in your space splits the tab of a terminal already running there. With `{ref}` (a commit or a ref) it creates a worktree detached there, without a branch. With `cwd` (an absolute path inside the directory of the space, not with `worktree`) the agent starts in that directory: a space on a folder such as `~/Source` starts agents in the repositories below it, in your own space without a dialog. Under a grant with `worktrees` that holds `space`, it needs no dialog and the new space joins the grant. Reusing an existing worktree is covered only when every space open on it is already in the grant; any other reuse (for example a worktree you opened yourself) asks, and its space joins no grant. Once you allowed [agents on new worktrees](#agents-on-new-worktrees), a new worktree needs no confirmation and no grant. Returns the terminal, with a `prompt` its `dispatch` id, and for a worktree its space, path and branch. A worktree it created is [removed when its work is over](/guide/agents#keeping-agents-running), and `wait_any` then answers `gone` for its terminal. |
| `start_shell` | `command`, `cwd?`, `name?`, `space?`, `env?` | Runs a long-running command, such as a scripted run (`["node", "run.mts"]`), in a new shell pane. `command` is an argument list, never a shell string; `cwd` defaults to the directory of the space, `space` to your own space. Returns the terminal id. The pane stays after the command ends, so you can read the output with `read_terminal` and `get_terminal` (exit code) and follow the work with `get_events` and `list_runs`. Not for short commands: use your own shell for those. |
| `create_space` | `directory`, `name?` | Makes a space for an existing directory, for example a checkout from `list_repositories`, so that `start_agent` and `start_shell` can use it (`space`). A space that already has the directory is returned unchanged (`created: false`) and nothing is asked. A project file with commands you have not trusted yet is refused and nothing is made: trust it in the app first. |
| `stop_terminal` | `terminal`, `mode?`, `force?` | Ends what a terminal runs, for example a scripted run you started with `start_shell`. `mode` `interrupt` (default) sends Ctrl-C to the foreground process and waits a few seconds; `close` closes the pane and ends its processes. `close` of a terminal with a running agent is refused unless `force` is true. The answer's `outcome` is `ended`, `running` (it ignored Ctrl-C; try `close`) or `gone` (it had exited already). `get_terminal` shows the state afterwards. |
| `write_terminal` | `terminal`, `text`, `enter?` | Types text into an existing terminal that runs no agent, for example the `shell` pane of a space; `enter` (default false) sends Enter after the text. **The text runs in your shell, with your rights**, so prefer `start_shell` for new work. Control characters other than newline and tab are refused (no signals, no escape sequences; `stop_terminal` interrupts). A terminal with a running agent is refused: use `prompt_agent`. |
| `prompt_agent` | `terminal` or `to`, `text`, `space?` | Types a prompt into another agent and returns its `dispatch` id. Refused while that agent is working or blocked. A `text` with a control character other than newline and tab or with an invisible format character (Unicode category Cf; U+200D inside an emoji is allowed) is refused, and the error names the character and its position; so is a `text` whose first non-space character is `!` (shell mode). A text starting with `/` (a slash command) is typed unchanged and gets no dispatch. `to` addresses a [group](#prompting-a-group) in your own space. |
| `request_grant` | `plan`, `spaces`, `tools`, `max_agents`, `worktrees?`, `duration_hours?` | Asks you once to let the agent coordinate a plan over several spaces without a dialog per write. You see the plan, spaces, tools and limit, and can deny or narrow it; with `worktrees` it also asks to start agents in new worktrees of those repositories, shown as its own line you can uncheck; with it, worktree starts from the granted spaces need no dialog and their new spaces join the grant. Waits up to 2 minutes. |
| `revoke_grant` | — | Ends the grant of the calling terminal when the plan is done. Stops no agent. |
| `record_run` | `event`, `repository?`, `run?`, … | Records the state of the agent's lead run (`start`, `plan`, `member`, `member_done`, `dependency`, `grant`, `decision`, `attention`, `resolved`, `note`, `resume`, `finish`) in an agent-events run `lead-<uuid>` that the [Runs](/guide/runs) view shows, so a new session can resume it with `read_run`. Never put a secret in it. poimen reads the recorded `grant`: if the poimen server no longer knows it (its state was lost, for example after a restart that could not keep it), the next write fails at once with `grant_lost` instead of waiting on a dialog, and the run shows an attention in the Runs view until the lead requests a new grant. |
| `report_done` | `dispatch`, `outcome`, `summary`, `files?` | Called once per prompt by an agent that another agent started or prompted, with the `dispatch` the prompt names (a stale one is refused and the error names the current one; leaving it out is deprecated and works for one release): `outcome` is `succeeded`, `failed` or `cancelled`, `summary` at most three sentences. poimen types one line with it into the starting agent as soon as that one is idle (after a [verify](/guide/project-file#verify), once it has ended, with its result), hands it to its `wait_agent`, and closes the run in the [Runs](/guide/runs) view. poimen may ask for a second report on the same dispatch when the project [sends a failed verify back](/guide/project-file#send-a-failed-verify-back-to-the-agent). |

`start_agent` and `prompt_agent` add a short instruction to the prompt that names the dispatch id and tells the agent to call `report_done` at the end.

#### Prompting a group

`prompt_agent` with `to` instead of `terminal` sends one text to several agents of your own space, never to yourself and never to another space:

| `to` | Prompts |
| :-- | :-- |
| `@all` | every other agent that is not working or blocked |
| `@idle` | every other agent that is `done` or `idle` |
| `@<kind>`, e.g. `@codex` | the agents of that kind that are not working or blocked |

The answer has one entry per prompted terminal in `results` (`sent`, `status` and `dispatch`, or `error` when that prompt failed) and the matching agents that were left out in `skipped`, with the `reason` (`working`, `blocked`, `error` for `@idle`, `hibernated`). Terminals without an agent are not listed, also one whose only status is a program's own report (OSC 7501). A `space` argument naming another space is refused: prompt a terminal there by its id.

### Confirmation

- In the **calling agent's own space**, `start_agent` (without `worktree`), `start_shell`, `stop_terminal` and `prompt_agent` just run.
- A **start on a new worktree** needs no confirmation in any space once you allowed that, see [Agents on new worktrees](#agents-on-new-worktrees).
- A **`start_shell`, `start_agent` without `worktree` and `create_space`** needs no confirmation in any space once you turned on [starts in other spaces](#starts-in-other-spaces-without-asking).
- In **any other space**, for **`create_space`** (also from the own space), and for a worktree start you did not allow, poimen asks you in the app and waits up to 60 seconds. A declined or unanswered request, or one while the app is not open, is refused.
- A [grant](#orchestrating-across-repositories) never covers `create_space`: under a grant it still asks every time, unless you turned on starts in other spaces.
- `write_terminal` asks **every time**, also in the calling agent's own space, and the dialog shows the text. The only exception is a terminal the same agent started with `start_shell`. No setting turns the question off.
- For `start_shell` the dialog shows all the call sets: the command line, then `cwd: <directory>` when the call sets `cwd`, then one `NAME=value` line per variable of `env`. A line break inside one of them is shown escaped (`\n`).
- The agent confirmation and the grant dialog show characters you would not see, such as a zero-width character or one that reverses the text, as `\u{…}` and warn you.
- Every write shows in the notification center with the terminal that made it. For every `start_shell`, asked or not, that notice has the command line, the directory and the names of the variables (`env: NAME`), never their values.

<Screenshot src="agent-confirm-dialog-dark.png" light="agent-confirm-dialog-light.png" alt="The dialog claude wants to start an agent in billing-api: the prompt it runs, the note that the space is not the one of claude and that it waits up to 60 seconds, and the buttons Decline and Allow once" caption="An agent asks to start an agent in another space; poimen waits for your answer (demo data, follows the site theme)." />

### The agent log

poimen-server records in `agents.log`, next to its `server.json` (macOS and Linux: `~/.local/state/poimen/agents.log`, Windows: `%LOCALAPPDATA%\poimen-server\agents.log`, see [logs](/guide/faq#where-are-the-logs)), which agent wrote where and who or what allowed it, also while the app is closed. [`poimen agent-log`](/guide/console#poimen-agent-log) prints it. Each line is one JSON object with a `time` (UTC) and an `event`:

| `event` | Written for | Holds |
| :-- | :-- | :-- |
| `write` | every `start_agent`, `start_shell`, `create_space`, `prompt_agent`, `write_terminal` and `stop_terminal` | `action`, `caller` (terminal), `space` (`id`, `name`; for `create_space` the caller's space), `terminal` (the target), `allowed_by`, `grant`, `text_len` |
| `confirmation` | every question you were asked, or would have been (`question`: `write`, or `worktree_rule` for agents on new worktrees) | `action`, `caller`, `space`, `terminal`, `answer`, `text_len` |
| `grant_request` | every `request_grant` | `caller`, the `spaces`, `tools`, `max_agents` and `worktrees` asked for, `plan_len`, `answer`, and `granted` (`id`, `spaces`, `tools`, `max_agents`, `worktrees`, `ends`; `null` when nothing was granted) |
| `grant_space_added` | a new worktree space that joined a grant | `grant`, `caller`, `space` |
| `grant_end` | every end of a grant | `grant`, `caller`, `spaces`, `reason` (`revoked`, `expired`, `lead_gone`, or `not_restored` after a server restart) |

`allowed_by` is `own_space`, `own_terminal` (a terminal the agent started itself, in another space), `dialog`, `grant` (with its id in `grant`), `worktree_rule` (agents on new worktrees), `cross_space_setting` (starts in other spaces) or `unknown` (an older `poimen mcp` that does not say). `answer` is `approved`, `declined`, `timeout`, `no_app`, or `withdrawn` (the agent took the question back, or the server shut down before you answered). The line of a grant request that an agent waits for as a task is written when the grant is made.

The log never holds the text of a prompt, a command or a plan, a value of an environment variable or the name of a terminal; only the length of the text, in characters. It does hold the names of spaces. A full log (256 KiB) moves to `agents.log.1`, replacing the older one; only your user can read the files. A line that cannot be written is dropped and changes nothing else. The log is a record, not a proof: the reason of a write is the one `poimen mcp` reports, and a process that runs as your user can change the file.

### Agents on new worktrees

The first time an agent starts an agent on a worktree, poimen asks once: **Allow agents to start agents on new worktrees without asking?** with the limit shown and editable. The answer is saved; no answer in 60 seconds counts as no. Change both at any time in **Settings > Backend > Agents** (`agents.worktreeStarts`, `agents.worktreeStartLimit`).

With a yes:

- a start that creates a new worktree needs no confirmation and no grant, in your own space and in any other;
- the agent that started it prompts and stops that worker without a confirmation;
- at most the limit (default 4) of agents started this way by one agent run at once, counting the agents those workers start; a start over it is refused;
- every such start shows in the notification center with the caller, the repository and the prompt;
- reusing a worktree that is not the caller's own worker (for example one you opened) still asks.

An agent that was misled by a text it read can use this up to the limit: it can start an agent with a prompt of its choice in any repository open in poimen. With a no, every worktree start asks, unless a grant with `worktrees` covers it. Every other write into another space is unchanged.

### Starts in other spaces without asking

Off by default. In **Settings > Backend > Agents**, the switch **Let agents start terminals and agents in other spaces without asking** sets `agents.crossSpaceStarts` to `"allow"` (any other value, an unreadable config or a missing home directory ask per call). Each machine reads its own config.

With it on:

- `start_shell`, `start_agent` without `worktree` and `create_space` need no confirmation and no grant, in any local space;
- the agent that started a terminal this way prompts and stops it without a confirmation;
- agents started this way count against `agents.worktreeStartLimit` (default 4, "agents started without asking" in the settings) together with the worktree starts above; an agent over the limit is refused and nobody is asked; a shell is never counted;
- every such start shows in the notification center with the caller, the space and the command line.

`prompt_agent`, `write_terminal` and `stop_terminal` into a terminal the agent did not start, grants, and the trust of a project file for `create_space` are unchanged. An agent that was misled by a text it read can open terminals and start agents with a prompt of its choice in any space open in poimen, and make spaces on any directory; it cannot write into or stop a session it did not start.

## Leading other agents

A typical loop of a lead agent:

1. `whoami` and `list_terminals` to see where it is and what runs.
2. `start_agent` per piece of work, best with `worktree: {issue}` so each worker has its own checkout.
3. `wait_any` on all workers (or `wait_agent` on one). On `blocked`, answer with `prompt_agent` or ask you.
4. Read the `report_done` report (in the `wait_agent` answer), or `read_agent` / `read_terminal` when there is none.

The sidebar shows which agent started which, and the Flow tab of the lead shows the agents it started.

The short `poimen-lead` skill of [GravionLabs/skills](https://github.com/GravionLabs/skills) teaches an agent this loop: when to split, one worktree per worker, wait instead of polling, how to handle a blocked worker.

## Orchestrating across repositories

A lead agent that drives work in several repositories (for example one scripted run per repository) uses these steps:

1. **Find and create spaces.** `list_repositories` gives the checkouts poimen knows; `create_space` makes a space for one that has none (you confirm each in the app, also under a grant, unless you turned on [starts in other spaces](#starts-in-other-spaces-without-asking)).
2. **Request a grant.** `request_grant` with the plan, the spaces, the tools and `max_agents` asks you once. Inside the grant the listed write tools need no dialog per call; every write still shows in the notification center. Anything outside it (another space, `write_terminal`, a worktree start without `worktrees` that you did not allow without asking) still asks. `create_space` cannot be among the tools: a request that names it is refused. With `worktrees`, a worktree start from a granted space needs no dialog and the new space joins the grant, so the lead prompts and stops that worker without one.
3. **Start the runs.** `start_shell` per repository, for example `["node", "run.mts"]` with `space` set. Record each with `record_run` `member` (`deliver_run` is the run id of the member's run).
4. **Wait.** `wait_any` on the run terminals and their runs; it returns at the first that is done, blocked, failed or finished. A wait on a scripted run terminal ends when its process exits, with the exit code. Watch details with `read_terminal`, `get_terminal`, `list_runs` and `get_events`.
5. **Handle a blocked session.** Read the question, answer it with `prompt_agent` (or ask you), write `record_run` `decision`, and wait again. Write a `note` at least every 20 minutes so the run is not shown as abandoned.
6. **Record and resume.** After every step write `record_run`. A new lead session calls `read_run` (without `run` it lists the open runs), asks you before taking one over (`record_run` `resume`) and re-checks the terminals, because the record may lag.
7. **Stop.** `stop_terminal` ends a run (`interrupt` first, `close` only if it ignores Ctrl-C), `record_run` `finish` closes the run and `revoke_grant` ends the grant.

How the app shows such a run: [Objective runs](/guide/objective-runs).

## Errors

A tool that fails returns a result with `isError` and the reason (unknown terminal, refused prompt, declined confirmation). An unknown tool or an invalid message is a JSON-RPC error. Every tool refuses a parameter it does not know and names it, also an unknown key in `worktree` of `start_agent`; the `env` of `start_shell` takes any variable name.
