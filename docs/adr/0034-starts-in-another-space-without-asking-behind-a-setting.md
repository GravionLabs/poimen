# ADR 0034: Starts in another space without asking behind a setting

- Status: Superseded by [ADR 0041](0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md)
- Date: 2026-12-06
- Issues: #1769
- Supersedes in part: [ADR 0012](0012-mcp-server-for-agent-sessions.md) ("Permissions": a start into another space asks per call, "there is no always": not once the user turned the setting on)
- Builds on: [ADR 0018](0018-scoped-write-grant-and-lead-runs-for-orchestration.md), [ADR 0026](0026-worktree-starts-need-no-confirmation.md)

## Context

An agent that starts a terminal or an agent in another space (`start_shell`, `start_agent` without `worktree`) or makes a space (`create_space`) asks the user in the app on every call, with 60 seconds to answer (ADR 0012). The owner starts terminals and agents from commands all day, and each start stops for a dialog. A grant (ADR 0018) avoids the dialogs for one lead run, but it belongs to one terminal and is asked for again in every run. ADR 0026 already lets worktree starts run without asking behind a setting; the other starts have no such switch.

The dialog guards against one risk: an agent misled by a text it read (an issue, a pull request, a web page) acts in a project the user did not point it at. A start is the smaller part of that risk: it opens a new pane and changes nothing that runs. Writing into a session that already runs (`prompt_agent`, `write_terminal`) or ending one (`stop_terminal`) is the larger part.

## Decision

- **A setting.** `agents.crossSpaceStarts` in the user config, `"ask"` (default) or `"allow"`, shown as a switch in Settings, Agents ("Let agents start terminals and agents in other spaces without asking"). There is no question that saves it on first use, unlike ADR 0026: the user turns it on in the settings.
- **What it covers.** With `"allow"`, these calls need no confirmation and no grant, whatever local space they target: `start_shell`, `start_agent` without `worktree`, and `create_space`. The terminal started that way counts as the caller's own for `prompt_agent` and `stop_terminal` of that caller, as in ADR 0026.
- **A limit.** At most `agents.worktreeStartLimit` (default 4) agents started without asking by one terminal chain run at once; starts under ADR 0026 and under this setting count against the same limit, which the settings view labels "agents started without asking". A start over it is refused with a reason that names the limit; nobody is asked. A shell started by `start_shell` does not count. Counting, the chain and "running" are those of ADR 0026.
- **Visible.** Every such start shows in the notification center with the caller, the target space and the command line with the prompt (`agent.write_notice`, `agent.wrote`).
- **Unchanged.** `prompt_agent`, `write_terminal` and `stop_terminal` into a terminal the caller did not start ask per call or need a grant. The trust of a project file is asked as before (`create_space` is refused while its commands are not trusted). A start a grant covers follows the grant (ADR 0018). Worktree starts follow ADR 0026.
- **One machine.** The server reads the setting from its own user config at every start and holds the count under the lock of ADR 0026 (`agent.worktree_register`), so no `poimen mcp` process decides for itself. The setting covers the machine whose server holds it; a remote machine reads its own config. A server without a home directory, a config that does not parse and any value other than `"allow"` ask per call.

## Risk

An agent misled by a text it read can open terminals and start agents with a prompt of its choice in any space open in poimen on this machine, and make new spaces on any directory, without anybody being asked; it can then prompt and stop the agents it started. It cannot write into or stop a session it did not start. The limit bounds how many agents run at once, not how many it starts over time; the notification shows each start but stops none; the setting turns the rule off. The owner accepts this rest of the risk by turning the setting on.

## Consequences

- Commands that open terminals or agents in other spaces run without a dialog once the user turned the setting on; the default stays as ADR 0012 decided.
- The server gains a second rule beside ADR 0026 that it reads at every start; the MCP tools `start_shell`, `start_agent` and `create_space` ask the server before they ask the app.
- `agents.worktreeStartLimit` now limits both rules; its label in the settings view changes, its key stays so existing configs keep working.
- Settings, Agents gains a switch; `docs/agents/settings/settings-view.md` and `docs/protocol.md` document the key and the rule.
- The code is a follow-up PBI.

## Alternatives

- An "always allow" for every write tool. One switch, but it also lets an injected prompt write into running sessions of other projects, the larger part of the risk.
- Remember the answer per target space ("always allow for this space"). Narrower, but it builds a list the user has to keep and revoke, and the dialog still comes for every new space; the owner asked for one switch.
- A longer grant (ADR 0018) without an end. A grant belongs to one lead terminal and has to end; a setting is the user's standing choice for the machine.
- A separate limit for these starts. One more number to set; one limit for "agents started without asking" is easier to understand.
