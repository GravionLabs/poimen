# Agents

## Status from hooks

Claude Code, GitHub Copilot CLI, Gemini CLI and Codex CLI report what they do through hooks that call `poimen-server hook` (Codex also through its `notify` program, both in `~/.codex/config.toml`; Codex runs a hook only after you trusted it there); opencode does so through a plugin poimen writes into `~/.config/opencode/plugins/`. poimen shows the result as **working**, **blocked**, **error**, **done** or **idle**:

- A finished turn reports **done**, which stays until the next prompt. A new session reports **idle**.
- A permission request reports **blocked** with the tool. A failed turn reports **error** and counts as waiting like blocked until the next working report.
- An agent that stays `working` without any hook report for `agents.silentAfter` minutes (default 10) is marked **silent**, because a hanging call looks like work in the terminal.

When poimen verified the work of an agent (the project's `verify`, run after it reported success), a **done** agent also says how that stands: `done, verifying`, `done, verify passed`, `done, verify failed (exit 3)`, `done, verify failed` (no exit code), `done, verify timed out` or `done, verify failed, sent back`. You see it in the sidebar row, the space card and the label of the tab's state dot; the tooltip of a worker row has a **Verify** line. A failed or timed-out verify counts as a warning: the dot takes the warning form and the pane counts among those that need a look. Unlike a warning the program reported, it does not ring and adds no notification.

The hook events behind these states: `Stop` (Claude Code) and `agentStop` (Copilot CLI) report done; `SessionStart` reports idle; `PermissionRequest` and `permissionRequest` report blocked with the tool; `StopFailure` and `errorOccurred` report error; `PostToolUseFailure` and `PostToolBatch` report working again. Claude Code gets the newer events only when its installed version knows them (`claude --version`); after a Claude Code update, *Repair* in **Settings > Backend > Server** adds the missing ones.

On the first start the setup dialog offers to install the hooks; later starts offer them for the agents that lack them (*Install hooks*, or *Not now*, which is remembered). Later, **Settings > Backend > Server** shows a table per agent (CLI, hooks, MCP) with *Repair*, *Install hooks* and *Add MCP server*. From a shell: `poimen integration install|uninstall|status claude|copilot|gemini|codex|opencode`. For each of them the same step registers the [MCP server](/guide/mcp#registered-with-the-hooks); Gemini CLI keeps both in `~/.gemini/settings.json`, Codex CLI in `~/.codex/config.toml`; opencode has its entry in `~/.config/opencode/opencode.json(c)`. An agent reads its hooks when it starts, so one that was already running needs a restart. Tools that have no hooks can report through `poimen-server report agent --state working|blocked|idle`, see [Agent scripts](/guide/scripts#tokens-in-the-sidebar). A hook that cannot report writes the reason to `hooks.log`, see [Where are the logs?](/guide/faq#where-are-the-logs).

## Attention

- A pane that turns **blocked** while you are not looking rings on its tab and sidebar row. One that turns **done** counts as unread. Space rows sum their panes. Viewing the tab clears both.
- The dock badge counts the waiting (blocked) agents and clears at 0; systems without dock badges ignore it. `CmdOrCtrl+Shift+A` jumps to the next one, and the status bar shows how many wait.
- The notification center keeps the last status changes.
- **System notifications.** While the poimen window is not focused, an agent that turns blocked or fails shows a notification of your system; one that is done does so when you turn `notifications.done` on. The title names the agent and what happened, the text names the space and the terminal. The question of the agent is added only with `notifications.showQuestion`, because a notification can show on a locked or shared screen. Nothing is shown for the first state after poimen connects, for a machine that is not connected, or with poimen closed; for that see [Notifications on your phone](/guide/installation#notifications-on-your-phone). On Windows a click on the notification while it is on screen brings poimen to the front and opens the tab of the agent; once it moved to the notification center of Windows the click is not reported. On macOS and Linux poimen does not learn of a click: it does what your system does with it, and **Next waiting agent** (`CmdOrCtrl+Shift+A`) opens the agent. At most 10 notifications are shown in 10 seconds; the notification center of poimen has all of them. The switches are under **Settings > Backend > Notifications**.
- A program can end with a **warning**: *done* with `tone=warning` in its [OSC 7501](https://github.com/GravionLabs/poimen/blob/main/docs/protocol.md) report means it ended without success and without an error, and you should look. Its dot has its own shape and color, the tooltip shows the message, and it counts as waiting like blocked and error.
- **Toasts and the notification center.** A short message (a toast) tells the result of something you did not watch, such as copied, pushed, exported or a failed settings write, and why it failed. A state that lasts, such as disconnected or read-only, stays inline where it applies. Agent events (waiting, done, failed) go to the notification center and, as described above, to system notifications, never to a toast.
- Optional sounds for blocked and done (`sounds`, under **Settings > Appearance**), a tone of your own or a built-in one.

<Screenshot src="blocked-dark.png" light="blocked-light.png" alt="A blocked agent: the space card is marked waiting: permission and the terminal shows the question Claude Code asks" caption="A blocked agent is marked on its card and its row; the status bar counts the waiting agents (demo data)." />

## Prompts and starting agents

- **Start agent...** in a pane's menu starts one of your `harnesses` in a shell pane.
- **Resume session...** in the menu of a space, of a shell pane and in the command palette lists the earlier Claude Code, Copilot CLI and Codex CLI sessions of the directory (start, last activity, first prompt). Picking one starts the harness with its `resumeArgs` in a new tab, or in the pane at its prompt. A harness without `resumeArgs` is not offered, and a space on a remote machine shows the entry disabled with the reason.
  - Of Codex CLI it lists the sessions its own resume picker shows, those started in the terminal or in VS Code, not those of `codex exec`, the MCP server or subagents. It reads `~/.codex/sessions` (not another `CODEX_HOME`, not archived or compressed sessions) and looks at the 300 newest sessions of all directories.
  - Codex reports only with its first turn, so it starts without waiting for that: a program that is missing shows as the error of the shell in the terminal.
- A read-only agent tab has a prompt bar above the terminal that sends a prompt without taking the controller. It is hidden while the tab controls the terminal (you type into the terminal then), and the text you typed is kept. It waits until the agent starts working (or blocks), and it tells you about an agent that stalls or waits at an approval, where nothing is sent; the text stays after a block.
- From a shell, `poimen prompt <terminal> <text>` does the same, see [Console](/guide/console#poimen-prompt).
- Agents can start and prompt other agents themselves through the [MCP server](/guide/mcp). The sidebar then shows which agent started which, and the Flow shows the agents an agent started.

## Chat view

**Open as chat** in the tab menu of a Claude Code, GitHub Copilot CLI or Codex CLI pane opens its conversation as an editor tab: your prompts, the answers as formatted text, and thinking and tool calls folded to one line each, with a prompt bar below. The terminal keeps running as it is. The [Agent board and chat](/guide/agent-board#the-chat-tab) page has the details, and the agent board that shows all your agents by what they need.

## Subagents and the Flow tab

The **Output panel** (`CmdOrCtrl+J`, **View > Toggle Output Panel** or the Output button in the top bar) follows the agent of the active tab and shows what its subagents do, read from the session transcripts of Claude Code, GitHub Copilot CLI and Codex CLI, read-only (subagents of Codex CLI are not shown). The **Flow** tab draws the run as a graph: the main agent, every skill call and every subagent, nested under the one that called them, with status, duration, tool calls and tokens per node. Agents started through the MCP tools appear as their own nodes; a click focuses their terminal. A Flow can also open as an editor tab.

### Output

Subagents do not write to the terminal, so poimen reads the agent's session transcripts, read-only, and watches the files without polling (only while the panel is open).

- **Claude Code:** the session id and directory come from the server's hooks; the files are `~/.claude/projects/<directory with every non-alphanumeric character as "-">/<session>.jsonl` and `<session>/subagents/agent-<id>.jsonl` with its `.meta.json` (type, description, tool use id). A subagent is done when its meta says `finished` or the main transcript holds a final result for its call (the acknowledgement of a background launch does not count).
- **Copilot CLI:** the only file is `~/.copilot/session-state/<session>/events.jsonl`, with the subagents in the same file. A `skill` call shows as a skill, a `task` call as a subagent, and a subagent is done at `subagent.completed` or `subagent.failed` (the immediate result of a background `task` does not count).
- **Codex CLI:** the file is `~/.codex/sessions/<year>/<month>/<day>/rollout-<local time>-<session>.jsonl` (another `CODEX_HOME` is not read), written with the first turn. Only the main agent is read from it: **Open as chat**, the Flow tab's main node and the board card show it, and Codex subagents are not shown.

The panel's dropdown lists the subagents (description, type, running or done, duration); the selected one streams its prompt, messages, collapsible tool calls with their results and the final report. It scrolls along until you scroll up; *Resume auto-scroll* jumps back. Unknown entries in a transcript are skipped. Codex CLI panes, other agents (`gemini`, `opencode` and others) and Copilot sessions in VS Code list no subagents. A pane on a [remote machine](/guide/remote-machines) is read through the machine's server; while the machine is not connected, the panel says why it is empty. Its visibility, height and tab survive a restart.

### Flow

The graph is laid out automatically, left to right or top to bottom (no manual placement). Edges run in call order from caller to callee; subagents that overlap in time sit side by side, and the skills and agents a subagent calls nest under it (a subagent whose call is not known is placed by its depth). The main node is labeled with the agent.

- Each node shows its kind (color of the bar at the top, icon and word) and its state (stripe at the left, border, sign in the corner and text). A line has the state of the node it leads to: done green with a check mark, failed red, running dashed and moving (still with reduced motion).
- Each node shows its status, its duration (live while it runs) and, for agents, how many plain tool calls (Bash, Edit and others) it made; those calls are counted, not drawn.
- Claude Code nodes also show their tokens: total input (input + cache read + cache creation) and output, compact (`12.3k`), live while the node runs. The main node adds the context fill at its latest message, a skill or subagent node the context fill when it started. The tooltip lists the four counts and the model. A skill's tokens are the calling agent's messages between its call and its result; a subagent's come from its own transcript and are not counted again in the parent. The main node of a Codex CLI session shows its tokens only when the session file has usage lines. Without usage data (Copilot CLI logs none) the row is hidden, never zeros. There is no cost in currency.
- A click on a subagent node opens its transcript in the Output tab.
- The canvas zooms (buttons, `Ctrl`+wheel), pans (drag), fits, has a minimap and a direction toggle (kept), and keeps its view while new nodes appear.
- With the focus on the canvas or a node, the arrow keys pan, `+` and `-` zoom and `0` fits.

**A script's run.** When the terminal runs a script that [writes a run](/guide/runs#report-your-own-runs), such as a loop with several agent sessions, the Flow draws the run: its tasks and workers instead of one agent's transcript. A worker of Claude Code, Copilot CLI or Codex CLI on this computer whose session was recorded has an arrow (**Show session of** …) that opens its skills and subagents below it (of a Codex CLI worker only the tool count and tokens, no subagents); **Retry** reads a session again that could not be loaded.

Known limits: a skill node shows no tool count (the transcript cannot attribute tool calls to a skill); a skill counts as done once its call has a result, so its duration is the call, not the work that follows, and skills are rarely shown running; the main node has no duration; *failed* comes from an error result of a skill or agent call.

<Screenshot src="flow-dark.png" light="flow-light.png" alt="The Flow tab: the main agent connected to two skill nodes and a started agent node" caption="The Flow of an agent that started another agent (node Started agent) and called two skills (demo data)." />

<Screenshot src="flow-subagents-dark.png" light="flow-subagents-light.png" alt="The Flow tab with a run of one main agent, subagents for implementing, reviewing and fixing, and the skills implementation and code-review nested under them" caption="A run with subagents and skills nested under the agent that called them." />

## Tokens and Claude limits

An agent row shows the tokens its session used (hover for input, output, cache read and cache write, compact as `12.3k`); the space row shows the sum (`1.2M`). poimen follows each Claude Code, Copilot CLI and Codex CLI session file with one file watch, without polling (for Claude the main transcript and the subagent files, each message counted once); a pane on a remote machine is read through its server and shows no total while the machine is not connected. A pane without a transcript (a shell, `gemini`) shows none, a Codex CLI session shows tokens only when its file has usage lines, and there is no cost in currency. The status bar shows how close you are to your Claude limits, for example `5h 62 %`, the premium requests of your Copilot plan and the limits of your Codex CLI login, read from its session file after a Codex turn on that computer, as old as that turn (`usage.claude` hides it).

Near a limit, poimen asks before you start an agent and refuses starts by agents and schedules (`limits.startGate`). Optionally, running Claude agents wait at a limit and go on after the reset (`limits.pause`), or are stopped just before it (`limits.signal`); for Codex there is no pause and no stop. [Accounts and limits](/guide/accounts-and-limits) has the details, and how to run Claude Code with more than one login.

## Keeping agents running

- **Keep awake.** `agents.keepAwake` keeps the computer from sleeping while a local agent works or a run is running.
- **Hibernation.** `agents.hibernateAfter` (minutes, off by default) lets the server end the process of an agent that has been done for that long and resume its session when you open it for input again. The terminal and its shell stay. Which agents qualify is in [Accounts and limits](/guide/accounts-and-limits#hibernate-idle-agents).
- **Finished workers are cleaned up.** When the agents in a worktree that [`start_agent`](/guide/mcp) created are done, and it is detached or its branch is merged (also squash-merged, with git 2.38 or newer) or deleted on the remote, poimen closes its terminals and removes it with the local branch. Nothing is forced: with uncommitted changes, unpushed commits, a terminal that still works or one you opened, it stays and its tab says why. A worktree you made is never removed. `agents.removeFinishedWorktrees: false` turns this off.
- **Classic renderer.** `agents.claude.classicRenderer` makes Claude Code write to the normal screen in poimen terminals, so scrollback, selection and search work.
