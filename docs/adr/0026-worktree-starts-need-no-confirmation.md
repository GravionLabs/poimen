# ADR 0026: A worktree start needs no confirmation

- Status: Superseded by [ADR 0041](0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md)
- Date: 2026-12-01
- Issues: #1554
- Supersedes in part: [ADR 0012](0012-mcp-server-for-agent-sessions.md) (a `start_agent` into another space asks per call: not for a new worktree), [ADR 0025](0025-worktree-workers-open-in-the-calling-space.md) (the grant paragraph "the worktree start itself still needs a grant with `worktrees` or the user's confirmation")
- Builds on: [ADR 0018](0018-scoped-write-grant-and-lead-runs-for-orchestration.md)
- Amended: 2026-12-06 (#1382): opencode reports through its plugin, so a grant counts it like any reporting harness

## Context

A lead agent of a delivery run starts every worker (implementer, reviewer) on a worktree of its own. Each such start asked the owner in the app, with 60 seconds to answer. In the run of GravionLabs/nixe#843 on 2026-12-01 two leads ended with `refused: the user did not answer in time`. A grant with `worktrees` avoids the dialogs, but it belongs to one terminal and has to be asked for in every run.

What the dialog protected:

- In the caller's own repository: nothing. The agent can already run `git worktree add` and any command there.
- For another repository: it was the only barrier against an agent that follows an injected instruction (an issue comment, a web page) and starts an agent with a prompt of its choice elsewhere.

## Decision

- Once the user allowed it, a `start_agent` with `worktree` that creates a **new** worktree needs no confirmation and no grant, whatever space it targets. The terminal started that way counts as the caller's own for `prompt_agent` and `stop_terminal` of that caller.
- **Asked once.** The first worktree start of an agent asks "Allow agents to start agents on new worktrees without asking?" with the limit shown and editable (`agent.worktree_rule_ask`). A yes saves `agents.worktreeStarts: "allow"` and the limit; a no, or no answer in 60 seconds, saves `"ask"`: worktree starts then ask per call as before, and the question does not come again by itself. Without an open app nobody was asked and nothing is saved. Both values can be changed in Settings, Agents, at any time.
- **A limit** (`agents.worktreeStartLimit`, default 4) is the brake: at most that many agents started this way by one terminal run at once. Agents that such a worker starts itself count against the limit of the terminal that started the chain. A start over it is refused with a reason that names the limit; nobody is asked. A running agent is one in a terminal that has not exited whose agent is not `done`, `error` or `gone`; a terminal whose agent has not reported yet (or never reports) counts until it is closed.
- **Visible.** Every such start shows in the notification center with the caller, the repository and the command line with the prompt.
- A start a grant covers follows the grant as before (ADR 0018, ADR 0025), except a harness without hooks, which the grant cannot count and the rule can; a grant that refuses for its own limit stays refused.
- Reusing an existing worktree is free only when everything open on it is a worker the caller started this way (spaces on it have a terminal, and all of them are such workers). Any other reuse asks per call, also one with nothing open.
- Unchanged: every other write into a space the caller did not create (`start_agent` without `worktree`, `prompt_agent`, `write_terminal`, `stop_terminal`, `start_shell`) asks or needs a grant.

The server holds all of it, so no `poimen mcp` process can count for itself: the setting is read from the server's user config at every start, the limit is checked and the worker added under one lock (`agent.worktree_register`), and the workers are kept in `worktree-workers.json` beside `server.json` so a restarted server keeps them. A server without a home directory, a config that does not parse and any value other than `"allow"` ask per call.

## Risk

An agent misled by a text it read can start agents with a prompt of its choice on a new worktree of any repository that is open in poimen, and prompt and stop them, without anybody being asked. The limit bounds how many run at once, not how many it starts over time; the notification shows each one but stops none; the setting turns the rule off. The owner accepts this rest of the risk.

The rule covers one machine: the setting is the one of the server's own user config, so the settings view changes it for this computer.

## Consequences

- A delivery run needs no grant for its worktree starts and no longer fails because nobody answered. Grants stay for the other writes across spaces.
- A harness without hooks may be started under the rule: unlike a grant's limit, this one counts its terminal. opencode was such a harness until #1382; it now reports through its plugin, so `start_agent` waits for it and a grant covers and counts it like Claude Code. No built-in harness is without hooks now; the exception stays for the next one.
- Protocol 13 adds the `agent.worktree_*` methods and events. An older server asks per call.
