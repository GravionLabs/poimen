# ADR 0041: Agents started without asking: worktree workers, other spaces and cleanup

- Status: Accepted (owner decision 2026-12-27)
- Date: 2026-12-17
- Issues: #2145
- Amended: 2026-12-27 (#2657: `create_space` is never covered by a grant)
- Supersedes: [ADR 0025](0025-worktree-workers-open-in-the-calling-space.md)
- Supersedes: [ADR 0018](0018-scoped-write-grant-and-lead-runs-for-orchestration.md)
- Supersedes: [ADR 0026](0026-worktree-starts-need-no-confirmation.md)
- Supersedes: [ADR 0027](0027-remove-the-worktrees-of-finished-workers.md)
- Supersedes: [ADR 0034](0034-starts-in-another-space-without-asking-behind-a-setting.md)
- Builds on: [ADR 0012](0012-mcp-server-for-agent-sessions.md)
- Builds on: [ADR 0014](0014-hibernate-idle-agents.md)
- Builds on: [ADR 0021](0021-mcp-2026-07-28-and-its-extensions.md)
- Not built: `request_grant` with `resume: <run id>` (a grant moved to a lead in another terminal), and the action "stop agents started under this grant" of the app.

This ADR consolidates the decisions in force in the ADRs it supersedes. It decides nothing new.

## Context

[ADR 0012](0012-mcp-server-for-agent-sessions.md) confirms every write of an agent into another space per call. Lead agents that coordinate delivery runs, and the owner who starts terminals and agents from commands, ran into that, and the answers came in steps.

- **The scoped grant (ADR 0018).** A plan over several repositories would mean dozens of dialogs, and a lead's context does not last a run of several hours. So one confirmed grant replaces the questions for one lead run, and the state of the run lives outside the session.
- **The full sidebar (ADR 0025).** `start_agent` with `worktree` always made a new space. A `deliver-lead` run added a space for the lead and one per worker; after a few runs the sidebar was full of short-lived spaces (the nixe sidebar on 2026-12-01). Where a worker opened depended on how its worktree was made, not on a rule.
- **The refused leads (ADR 0026).** Every worker start on a new worktree asked, with 60 seconds to answer. In the run of GravionLabs/nixe#843 two leads ended with `refused: the user did not answer in time`. A grant avoids the dialogs, but it belongs to one terminal and is asked for in every run. In the caller's own repository the dialog protected nothing; for another repository it was the only barrier against an agent that follows an injected instruction.
- **The left-over worktrees (ADR 0027).** A worktree of `start_agent` and its terminal stayed until a person removed them. The delivery skills only found the worktrees of one host: after one run of a PBI four were left.
- **A dialog on every cross-space start (ADR 0034).** `start_shell`, `start_agent` without `worktree` and `create_space` asked on every call. The dialog guards against an agent misled by a text it read. A start is the smaller part of that risk: it opens a new pane and changes nothing that runs. Writing into a running session or ending it is the larger part.

## Decision

A per-call confirmation (ADR 0012) stays the default. The user may replace it for one lead run with a scoped grant, or in advance for worktree starts and for starts in another space.

### Where a worker opens

- A `start_agent` with `worktree` opens the agent in the space it targets: `space`, or the caller's own space when `space` is absent. The terminal gets the worktree as its directory. A new space is made only when the caller asks with `new_space: true`.
- Each worker gets a tab of its own, named after the terminal (`name`), so the caller names it after the issue and the role (`#845 implement`, `#845 review`).
- One worktree is one tab: a later worker of a worktree splits the tab of a terminal still running in that worktree in the same space; a worktree with no running terminal there gets a new tab.
- `tab.split` takes the optional `started_by`, so that a worker made by a split counts for the limit of a grant and for `stop_terminal`; an old client without it still splits.
- The run that started the workers closes their terminals at its end (`stop_terminal` with `mode: close`). The tab closes with it; no space is left.

### Worktree starts

- Once the user allowed it, a `start_agent` with `worktree` that creates a **new** worktree needs no confirmation and no grant, whatever space it targets. The terminal started that way counts as the caller's own for `prompt_agent` and `stop_terminal` of that caller.
- **Asked once.** The first worktree start of an agent asks "Allow agents to start agents on new worktrees without asking?" with the limit shown and editable (`agent.worktree_rule_ask`). A yes saves `agents.worktreeStarts: "allow"` and the limit. A no, or no answer in 60 seconds, saves `"ask"`: worktree starts then ask per call, and the question does not come again by itself. Without an open app nobody was asked and nothing is saved. Both values can be changed in Settings, Agents, at any time.
- **Reuse.** Reusing an existing worktree is free only when everything open on it is a worker the caller started this way (spaces on it have a terminal, and all of them are such workers). Any other reuse asks per call, also one with nothing open, unless a grant covers it.
- A start a grant covers follows the grant, except a harness without hooks, which the grant cannot count and this rule can; a grant that refuses for its own limit stays refused.

### Starts in another space

- **A setting.** `agents.crossSpaceStarts` in the user config, `"ask"` (default) or `"allow"`, is a switch in Settings, Agents ("Let agents start terminals and agents in other spaces without asking"). No question saves it on first use: the user turns it on in the settings.
- **What it covers.** With `"allow"`, `start_shell`, `start_agent` without `worktree` and `create_space` need no confirmation and no grant, whatever local space they target. The terminal started that way counts as the caller's own for `prompt_agent` and `stop_terminal` of that caller.
- The trust of a project file is asked as before: `create_space` is refused while its commands are not trusted. A start a grant covers follows the grant. Worktree starts follow "Worktree starts".

### Limit, count and visibility

These hold for both rules, worktree starts and starts in another space.

- **One limit.** At most `agents.worktreeStartLimit` (default 4) agents started without asking by one terminal chain run at once; the settings view labels it "agents started without asking". Agents that such a worker starts itself count against the limit of the terminal that started the chain. A start over the limit is refused with a reason that names it; nobody is asked. A shell started by `start_shell` does not count.
- **Running.** A running agent is one in a terminal that has not exited whose agent is not `done`, `error` or `gone`; a terminal whose agent has not reported yet (or never reports) counts until it is closed.
- **Visible.** Every such start shows in the notification center with the caller, the target (the repository of a worktree start, the space of a start in another space) and the command line with the prompt (`agent.write_notice`, `agent.wrote`).
- **The server holds it,** so no `poimen mcp` process counts or decides for itself. It reads the settings from its own user config at every start, checks the limit and adds the worker under one lock (`agent.worktree_register`), and keeps the workers in `worktree-workers.json` beside `server.json`, so a restarted server keeps them.
- **Fail closed.** A server without a home directory, a config that does not parse and any value other than `"allow"` ask per call.
- **One machine.** A setting covers the machine whose server holds it; a remote machine reads its own config, and the settings view changes it for this computer.

### What asks or needs a grant

- `prompt_agent`, `write_terminal` and `stop_terminal` into a terminal the caller did not start ask per call or need a grant; `write_terminal` into such a terminal is never covered by a grant.
- `start_shell` and `start_agent` without `worktree` into a space the caller did not create ask per call or need a grant while `agents.crossSpaceStarts` is not `"allow"`.
- `create_space` asks per call, also from the own space, while `agents.crossSpaceStarts` is not `"allow"`; a grant never covers it.
- A worktree start asks per call or needs a grant with `worktrees` while the user has not allowed it, and for a reuse that is not free.

### The scoped grant

- The grant is held by the **server**, not by the MCP process. `poimen mcp` sends each write with its caller terminal, the server answers `covered` or `needs confirmation`, and `poimen mcp` asks the app only on the second answer. The server counts `started_by` agents for the limit. The grant guards `poimen mcp` as the per-call confirmation does: a process that speaks the socket protocol itself is not stopped by it (ADR 0012).
- **Spaces** by server-resolved space id, a fixed list at grant time. Names the agent supplies are never matched. A space the lead creates later (`create_space`) is added only through the same confirmation (a "plan change"), never silently; the one exception is the worktree space below.
- **Tools:** a subset of `start_agent`, `prompt_agent`, `start_shell` and `stop_terminal`. `write_terminal` into a terminal the lead did not start and `create_space` are never covered: a request that names one of them is refused. A stored grant of an earlier version that lists `create_space` is restored and covers its other tools only.
- **Maximum parallel agents:** a number across all granted spaces, counted by the server from agents the lead started (`started_by`) that are not `done`, `error` or `gone`. A start over it is refused with the reason, not queued.
- **Duration:** ends at the first of the end of the lead run (`run.finished`, or the lead terminal gone), revocation, or an expiry, default 8 hours and at most 24; there is no grant without an end.
- It never covers another machine. A remote machine is reached through its own `poimen mcp` and needs its own grant, confirmed on its own (ADR 0008, ADR 0012).
- **`request_grant`** takes the plan summary, spaces, tools, limit and duration. The server sends `agent.confirm` with a grant reason to the apps. The app shows a dialog (`app-dialog-shell`) with the lead agent, each space by name and path, the tools, the limit and the end, with Cancel focused (`cancelDefault`); a timeout counts as "no". The user cannot widen it, only deny or narrow (uncheck spaces, lower the limit). Without a connected app, or outside a poimen terminal, no grant is given.
- **While active,** the app lists the grants (lead, spaces, count of running agents, end) in the notification center and a status bar entry, and every covered write is still announced with `agent.write_notice`/`agent.wrote`. Covered writes need no dialog; blocked agents still wait for the user or the lead.
- **Revoking.** The user revokes in the app (the entry, or the stop control of the lead's run); the lead revokes its own grant (`revoke_grant`) and does so at its end; the server revokes when the duration ends or the lead terminal is closed. New writes fall back to the per-call confirmation, or refusal without an app. Running agents are left alone: revoking ends no terminal and sends no input. The app offers "stop agents started under this grant" as a separate action with a confirmation, with `stop_terminal` semantics for the listed terminals only.

#### Worktree starts under a grant

- A grant may carry `worktrees: true`. The lead asks for it in `request_grant` (default `false`), and the dialog shows it as its own line with the blast radius. The user can uncheck it; an answer never adds it when it was not asked.
- It covers `start_agent` with `worktree` only when the grant has `worktrees: true`, `start_agent` among its tools and the **source space** among its spaces.
- A worker in a granted space needs no new space, so nothing joins the grant. Reusing an existing worktree is covered only when everything open on it, spaces on it and terminals working in it, is in the caller's grant; a worktree the user opened in a space of their own asks per call.
- With `new_space: true`, the new space **joins the grant** by its server-resolved id, as an explicit add right after it is created and without a second dialog. The server adds it only when the grant is the caller's, has `worktrees`, contains the source space, and the new space's directory is a linked worktree of the source space's repository (same git common directory). The grant never matches any space of a granted repository. The add and its announcement happen together; a grant revoked or run out in between refuses it. A failed add closes the new space and fails the start; the worktree directory may stay.

### Lead runs

- The grant belongs to one terminal, the **lead terminal**: the one whose id (`POIMEN_TERMINAL_ID`) called `request_grant`. The server stores it (`grant.lead_terminal`) and refuses the grant for another terminal.
- A grant lasts as long as the lead terminal, not as long as its session: an agent session resumed in the same terminal (also after hibernation, ADR 0014) uses it with no dialog. A lead in **another** terminal calls `request_grant` with `resume: <run id>`; the server presents the old grant's spaces in the dialog and on confirmation transfers the lead terminal and ends the old grant.
- One lead run has at most one active grant; a second `request_grant` for the same run replaces it after confirmation.
- The **state of a run** is an agent-events run of the lead, not server state: `<git-common-dir>/.agents/events/<run>.jsonl` of the repository of the lead's space, run id `lead-<secs>`, written by the MCP tools of the lead. It uses core events only: `run.started` (title = the user's request, `host["poimen.terminal"]` = lead terminal), one `task.started`/`task.finished` per member run (task id `<repo-slug>#<n>`, `attention` for a blocked session with the terminal id in its `detail`, `attention.resolved` when answered), `progress` for notes and `run.finished` at the end. Fields the core reader ignores go in events of profile `orchestrate@1`: `plan`, `member`, `grant` (never a secret) and `decision`.
- **Resume.** A new lead session finds the open `lead-*` run with `list_runs` and reads it: open tasks are the members still to watch, the last `plan` is the plan, `member` records map them to terminals. It then re-checks the server, which stays authoritative for terminals; the run record is authoritative for the plan and decisions. The lead writes a `progress` event at least every 20 minutes while it waits, so the run is not marked abandoned. A run shown as abandoned is offered to the user as "resume or close", never resumed silently.
- **Across a restart.** The server writes its grants to `server.json` (mode 0600) on every change, before the request is answered, with a bounded list of ended grants (`revoked`, `expired`, `lead_gone`), each until its `expires_at` has passed; a replaced or transferred grant counts as `revoked`, and unanswered requests are never written. A restarted server restores a grant only when it adopted the live lead terminal (ADR 0009) and `expires_at` is still ahead; spaces that no longer exist are dropped, and a grant left with none is dropped. Restore never creates a grant the file did not hold and never extends `expires_at`. A damaged or newer `server.json` yields no grants, not a part of them and none from a backup.
- **`grant_lost`.** When a write of a lead is covered by no live grant and the grant id recorded in its run is neither active nor ended on the server, the write is refused with `grant_lost` and no dialog is shown, so the lead calls `request_grant` again. An attention `grant-lost-<grant>` is raised once on the lead's own run; if it cannot be written, the write stays refused and the tool result says so. A recorded grant that ended for a known reason asks per call, and the answer names the reason. A lead without an open run, or whose run records no grant, keeps the per-call behavior. The recorded id is not trusted: it can turn a question into a refusal, never a write into a covered one.

### `wait_any`

- `wait_any` (`terminals[]`, `timeout_s?`) is `wait_agent` over several terminals: it subscribes to the server's events before reading statuses, returns the first terminal that is `done`, `blocked`, `error` or `gone` with the status, the blocked notification text and the `report`, and lists the others still running. It is a read tool: any space, no confirmation, and it never polls. It answers `gone`, with a note, for a terminal closed before the wait started.
- It is the fallback for harnesses without MCP Events, and runs as a task for a client that declares Tasks (ADR 0021).

### Cleanup of finished worktrees

`poimen-server` removes a worktree, with the terminals of its workers, once the work in it is over. It is on by default; `agents.removeFinishedWorktrees: false` turns it off, and an unreadable config counts as off.

- **Only what `start_agent` created.** `terminal.create` carries `worker_worktree`; the server records a worktree the start made (`worker-worktrees.json` beside `server.json`) and marks it with a file in the worktree's own git directory. A reused worktree gets no record; another one later made at the same path has no marker.
- **When.** Every worker listed is `done` for two minutes, the last one that ran ended `done`, and the worktree is detached, or its branch is merged into `release/next` or the default branch of `origin`, or the branch was on `origin` and is not any more. A squash merge counts as "merged": merging the branch into that base would not change the tree of the base (`git merge-tree --write-tree`, git 2.38 or newer; a conflict or an older git keeps the worktree). A branch without a commit of its own is not "merged". A worktree that stays is checked, and `origin` asked, at most once a minute.
- **Nothing is forced.** The worktree stays with uncommitted or untracked changes; with a commit that is on no remote branch (the last commit seen on `origin/<branch>` counts, so a squash merge with a deleted branch does not keep it); with another branch checked out, a protected branch, a lock or another worktree inside it; with a terminal that is not its worker's, a space open on it, input or an unsent prompt after `done`, or a running child task; with a report its busy starter was not told of yet (that one waits without a reason).
- **The user's stays the user's.** A terminal without `started_by` in it marks the record for good.
- **Project rules** are those of "Clean up merged tasks": a trusted `teardown` runs first (once per piece of work); an untrusted one, or a task mode with its own `cleanup` command, keeps the worktree.
- **The reason** a worktree stays is the token `worktree_kept` on its terminals; the app shows it on the sidebar row and the tab.
- The local branch is deleted only while it is at the checked commit. Remote branches are never deleted.

## Risk

The owner accepted these.

- **Worktree starts.** An agent misled by a text it read can start agents with a prompt of its choice on a new worktree of any repository open in poimen, and prompt and stop them, without anybody being asked.
- **Starts in another space.** With the setting on, it can also open terminals and start agents with a prompt of its choice in any space open in poimen on this machine, make new spaces on any directory, and prompt and stop the agents it started. It cannot write into or stop a session it did not start.
- The limit bounds how many agents run at once, not how many are started over time; the notification shows each start but stops none; the settings turn the rules off.
- **Grants.** A lead that is injected can prompt agents in the granted spaces for up to the grant duration; the dialog says so. The caller's terminal id comes from the request, so a local process that claims the lead's id can use the grant. With `worktrees`, the grant also reaches new worktrees of its repositories, and the limit does not bound how many are made over its duration. A process that runs as the user can write `server.json` and forge a grant, or put back a revoked one until its `expires_at`. If writing the file fails, a restart can bring back the earlier state.

## Consequences

- A delivery run needs no grant for its worktree starts and no longer fails because nobody answered; a `deliver-lead` run whose lead runs in the repository's space opens no new space. A caller that needs a new space passes `new_space: true`.
- One confirmation covers a whole plan, and the user sees and can revoke it. A scripted run that is not a lead run has no grant and confirms per call. A plan over several machines needs one grant per machine.
- Removing finished worktrees is the second case besides hibernation (ADR 0014) in which the server ends a terminal without a user action.
- Closing a worker's terminal drops its `report_done` report; a lead reads it within the two minutes. A worker of a harness without status reports is never `done`, so its worktree stays. Ignored files go with the worktree, as with `git worktree remove`. Worktrees without a record stay.
- An older server asks per call for worktree starts, ignores `worker_worktree` and removes nothing.

## Alternatives

The ADRs superseded here record what they rejected. The main ones:

- "Always allow" per tool or for every write: it lets an injected prompt write into running sessions of other projects.
- Remembering the answer per target space: a list the user has to keep and revoke.
- A grant held by the MCP process, or tied to the agent session id: the server can enforce it and survive, and the terminal id is stable across sessions.
- A grant that matches any space of a granted repository: it would cover spaces the user opens for their own work.
- A separate limit for starts in another space: one limit is easier to understand.
- Stopping all agents on revoke: it ends terminals on its own and loses work.
