# ADR 0012: MCP server for agent sessions

- Status: Accepted (owner decision 2026-12-17); partly superseded by [ADR 0026](0026-worktree-starts-need-no-confirmation.md) and [ADR 0034](0034-starts-in-another-space-without-asking-behind-a-setting.md): "Permissions"
- Date: 2026-11-15
- Issues: #612
- Builds on: [ADR 0006](0006-poimen-console-with-herdr-scope.md)
- Amended by: [ADR 0018](0018-scoped-write-grant-and-lead-runs-for-orchestration.md) (scoped write grant for lead runs, `wait_any`, run state of a lead), [ADR 0021](0021-mcp-2026-07-28-and-its-extensions.md) (MCP `2026-07-28`, long waits as tasks, events, skills)
- Superseded in part by: [ADR 0026](0026-worktree-starts-need-no-confirmation.md) (a start on a new worktree needs no confirmation once the user allowed it), [ADR 0034](0034-starts-in-another-space-without-asking-behind-a-setting.md) (`start_shell`, `start_agent` without a worktree and `create_space` in another space need no confirmation once the user turned the setting on)

## Context

Agents run in poimen terminals, and poimen-server knows what the app shows: spaces, terminals, the agent status that the hooks report, token counts and (through `poimen-core`) the runs of agent-events. The agent itself cannot ask for any of it. Two needs follow (#583):

- An agent should see its surroundings: which spaces and terminals exist, which agents work or wait, which space it runs in, which deliver runs are open.
- An agent should act in them: start another agent in a terminal, or prompt one, without the user typing it.

The Model Context Protocol (MCP) is the interface that Claude Code, Copilot CLI and Gemini CLI already load tools from. A local MCP server started by the agent over stdio needs no open port and no stored secret, which fits [ADR 0008](0008-remote-machines-over-ssh.md).

The pieces exist: `poimen-client` has the requests and `Client::start_agent`/`prompt_agent` (`agent.rs`), `docs/protocol.md` documents them, the console binary `poimen` ([ADR 0006](0006-poimen-console-with-herdr-scope.md), #170) already holds a CLI over `poimen-client`, and a poimen terminal sets `POIMEN_SOCKET` and `POIMEN_TERMINAL_ID`. `poimen_core::agent_events` is the reader of runs that the app uses.

The risk is write access. An agent that can prompt any terminal can type into the shell or the agent of another project, so a prompt-injected agent would reach everything poimen manages.

## Decision

poimen offers an MCP server for agent sessions, and writes outside the caller's own space need the user's confirmation in the app.

### Shape

- `poimen mcp` is a subcommand of the console binary (#170). The agent starts it as a stdio MCP server (JSON-RPC over stdin and stdout); it ends when stdin closes.
- It is a client of poimen-server like `poimen ls` and `poimen send`: it uses `poimen-client` only and the requests of `docs/protocol.md`, with no protocol code of its own. The server is `terminal_socket_path()` (`POIMEN_SOCKET` in a poimen terminal, else the default). It never starts or stops a server.
- The server stays the owner of state. The MCP process keeps no state beyond the caller's id and reads the server on every call.
- Out of scope: GitHub data, Changes and Flow.

### Tools

Read tools:

- `list_spaces`: spaces with their tabs.
- `list_terminals`: terminals with space, name, status, agent kind, agent status and tokens.
- `current_space`: the space and terminal of the caller, found through `POIMEN_TERMINAL_ID`. Outside a poimen terminal it answers that there is none.
- `list_runs`: deliver runs of a repository, read with `poimen_core::agent_events` (the same reducer and `Tailer` as the app).
- `wait_agent` (#979, `terminal`, `timeout_s?`): returns when the agent of the terminal is `done`, `blocked`, in `error` or `gone` (also a closed or exited terminal), or at the timeout, with the status and, when blocked, the notification text. A terminal started with a command that reports no agent status is `running` until it exits; a wait ended by an exit names the `exit_code` (#2304). It subscribes to the server's events before it reads the status and never polls. A read tool: any space, no confirmation. It adds the terminal's `report` when the agent called `report_done`.
- `report_done` (#980, `outcome`, `summary`, `files?`): the agent started with `start_agent` reports its result once at its end. The server stores it on the terminal (`terminal.report_done`) and types one line into the starting agent when that is idle or done (it waits while the starter works; never the summary); the tool also writes `run.finished` (reason = the summary) to the agent-events run whose `host["poimen.terminal"]` is the caller, else a new run file `agent-<terminal>-<secs>`, so the Runs view shows it. `start_agent` records `started_by` and appends a preamble naming the tool to a given prompt. Since #1347 `start_agent` and `prompt_agent` give each prompt a dispatch id (in the preamble and the answer); only a report on the latest one is accepted, and a report without it works for one release. Orca's `worker-dispatch-preamble` and mailbox are the model.
- `read_agent` (#979, `terminal`): the last assistant message of the agent's transcript with the session id, through `agent.transcript` (the `main` update's `last_message`), so it also works for a terminal of a remote machine. An agent without a transcript is a tool error. A read tool: any space, no confirmation.
- `read_terminal` (#1154, `terminal`, `lines?` default 50, max 500): the last lines of any terminal as plain text, from an observer attach (the server's snapshot of screen and scrollback replayed into a private emulator), with whether the terminal runs; cut to 64 KiB with a note. It sends no input and never takes the control. **Decision: a read tool, any space, no confirmation.** Terminal output can hold secrets that a transcript does not show, but the confirmation exists to stop an agent from *acting* in another space; any process of the user can already observe every terminal on the socket (`poimen attach`), so a dialog would stop nothing that a shell command does not do, and it would make the tool useless for its main use, a deliver loop in another space. The tool names no more than the id the agent already got from `list_terminals`.

Write tools:

- `start_agent` (`Client::start_agent`): starts an agent in a terminal, optionally in a new terminal of a space.
- `prompt_agent` (`Client::prompt_agent`): types a prompt into the agent of a terminal, refused while that agent is working or blocked, as for `poimen prompt`. Since #1348 `to` (`@all`, `@idle`, `@<kind>`) in place of the terminal prompts the other agents of the caller's own space, with one result per terminal and the busy and hibernated ones listed as skipped; a group never reaches another space, so it asks nothing. Orca's group addresses are the model.
- `write_terminal` (#1184, `terminal`, `text`, `enter?`): types into an existing terminal that runs no agent. Marking: a terminal is "started by an agent" when `Terminal.started_by` (#982, set from `POIMEN_TERMINAL_ID` by `start_agent` and `start_shell`) is the caller's terminal. Only such a terminal takes text without a question; every other target, also in the caller's own space, needs a confirmation that shows the text, and no setting turns it off. Control characters other than newline and tab are refused (no signals, no escape sequences; `stop_terminal` interrupts). A terminal with a running agent is refused (`prompt_agent`).

Results are text and structured content with ids that the tools accept. Tool errors are MCP errors with the server's `code` and `message`, never a crash.

### Permissions

- A write tool acts freely in the space of the calling terminal (the space of `POIMEN_TERMINAL_ID`).
- A write tool that targets any other space needs a confirmation in the app. The app shows the agent, the target space and terminal, and the prompt or command; the call waits for the user's answer, and a timeout counts as "no". The confirmation is per call; there is no "always" (one scoped grant per lead run is decided in [ADR 0018](0018-scoped-write-grant-and-lead-runs-for-orchestration.md)).
- Without a connected app, or outside a poimen terminal (no `POIMEN_TERMINAL_ID`), a write to another space is refused with the reason. Read tools do not need the app.
- The check uses the space id of the target, resolved by the server, and not names that the agent supplies. The request reaches the app as `agent.confirm` and the event `agent.confirm_requested` for subscriptions of kind `app`, answered with `agent.confirm_answer` (`docs/protocol.md`, #615); every write is also announced to the app (`agent.write_notice`, `agent.wrote`) for the notification center. The confirmation guards `poimen mcp`; a process that speaks the socket protocol itself is not stopped by it.

### Relation to agent-events

Deliver runs come from the same core reader as the app: `poimen_core::agent_events` (agent-events core only). The MCP tools never write events. The status of agents comes from the hook reports that the server already keeps.

## Consequences

- An agent can plan with knowledge of the workspace, and a lead agent can start and prompt others. Both use the status the user sees.
- The app gains a confirmation dialog for cross-space writes, and the protocol gains the request that carries it (#615).
- Writes by an agent stay bounded to its own space unless the user agrees each time. That costs interruptions for cross-space work; "always allow" can come later as a separate decision.
- The tool list becomes an interface to keep stable and documented. New tools (GitHub, Changes, Flow) need their own decision.
- Delivery is split: read-only tools #613, installation as an integration next to the hooks (`poimen-server integration install`, the kinds of `integration.rs`) #614, write tools #615.
- A remote machine is reached through its own `poimen mcp` on that machine; this ADR adds no cross-machine tool.

## Alternatives

- Extend the CLI only (`poimen ls`, `poimen prompt`). Agents can already run it, but they need instructions on how, and the output is for people. MCP gives typed tools that every supported agent lists by itself. The CLI stays.
- An MCP server inside poimen-server over HTTP. It would open a port and need credentials, which ADR 0008 avoids, and it could not tell which terminal calls.
- A separate binary `poimen-mcp`. One more artifact to ship and sign; the console binary already has the client code and the packaging.
- Writes free in every space. Simple, but one injected prompt would reach every project and terminal.
- Writes never outside the own space. Safest, but rules out a lead agent coordinating work in several spaces; the confirmation keeps that possible.
- Confirmation in the agent's own permission prompt only. The agent harness does not know which space is the target, and not every harness asks.
