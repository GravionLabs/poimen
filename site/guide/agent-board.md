# Agent board and chat

The agent board shows every agent you run as a card, sorted into lanes by what it needs from you. The chat tab shows the conversation of one agent as text, with a prompt bar below it. Both take no controller and never end a terminal; the board can answer an agent's question, and the chat can send a prompt.

<Screenshot src="agent-board-dark.png" light="agent-board-light.png" alt="The Agents tab with four lanes: Needs you holds a Claude Code card that asks to allow cargo test with the buttons Allow once and Deny, Working two cards, Done a review agent and a Copilot card, Idle is empty" caption="The agent board with agents in three spaces and on a machine (demo data, follows the site theme)." />

## Open the board

| To | Do this |
|---|---|
| Open the board | **Agents** in the activity bar, `CmdOrCtrl+Shift+B`, **Open Agents** in the command palette or **View > Open Agents** |
| See the counts without opening it | Hover **Agents** in the activity bar: it shows how many agents are in each lane |
| Search | Type in the field above the lanes. The shortcut puts the cursor there |

The board opens as one tab, at most once. It lists the agents of this computer and of every connected [machine](/guide/remote-machines).

## The lanes

A terminal gets a card once its agent has reported through its hooks, see [Status from hooks](/guide/agents#status-from-hooks). A plain shell has no card, and neither does an agent on a machine that is not connected.

| Lane | Holds |
|---|---|
| **Needs you** | Agents that are **blocked** (a permission or a question) or ended a turn with an **error** |
| **Working** | Agents that are working |
| **Done** | Agents that finished a turn you have not looked at yet, also those that ended with a warning |
| **Idle** | Agents you have looked at since they finished, agents that wait for a first prompt, and terminals whose program has ended |

A done agent moves from **Done** to **Idle** once you look at it: open its card, or look at its tab while it is done. Its next turn puts it back. Within a lane the newest card is on top.

## Cloud runs

The [agentic workflows](https://github.github.com/gh-aw/) (gh-aw) of the repositories with a space on this computer have a card per run on GitHub Actions, marked **cloud**. This is experimental.

| Lane | Holds |
|---|---|
| **Working** | Running runs |
| **Needs you** | Failed runs |
| **Done** | Other finished runs of the last 24 hours |

A cloud card shows the workflow, repository, trigger, actor and state. A click opens the run on GitHub in your browser; it has no terminal. The search and the **Repository** and **Machine** (`local`) chips apply to it; with a **Space** chip chosen it is hidden.

When a run you saw unfinished fails, or finishes and has created a pull request, you get an entry in the notifications and the sound. Click the entry to open the run or the pull request. The pull request is only known with the `gh aw` extension installed (`gh extension install github/gh-aw`).

## What a card shows

- The agent's icon and the name of its terminal, in bold while it changed and nobody looked. A done card that ended with a warning says **with a warning**. A done card of verified work also says how the verify stands after the name, for example **verify passed**; a failed or timed-out verify is shown in the warning style.
- **no update for 12 min** on a Working or Needs you card whose agent has sent nothing for `agents.silentAfter` minutes (default 10).
- For Claude Code, GitHub Copilot CLI and Codex CLI (whose subagents are not shown): your last prompt (**You:** …) and the agent's last answer, one line each, read from the session transcript. Other agents show their last message.
- The question of a blocked agent, in a box of its own, with a button per choice when it can be [answered on the card](#answer-a-question-on-its-card).
- Below: the repository, the machine (`local` for this computer), the branch with **(worktree)** for a linked worktree, the pull request of the branch, and how long the card has been in its lane.

## Answer a question on its card

When Claude Code asks for a permission or asks you to choose, its card in **Needs you** has a button per choice below the question: **Allow once** and **Deny** for a permission, the agent's own labels for a question.

1. Read the question. For a permission it is the whole call, for example `Bash: cargo test -p billing`.
2. Click a choice. The agent goes on, and the card leaves **Needs you** with its next report. The card does not open.

With the keyboard: move to the card with the arrow keys, then Right arrow to a choice and Enter.

An answer counts only for the question you see. When it was answered elsewhere or changed meanwhile, nothing is sent and the card says so and shows the current question. **Allow once** allows this one call; there is no lasting permission from the board.

A card without buttons is answered in the terminal, see below. That is the case for other agents, a question with several parts or several answers, a call too long to show whole, and a server too old to report its questions.

## Open an agent from a card

1. Click a card. A dialog shows the live terminal of the agent, read-only, and the card counts as seen.
2. Choose what to do:
   - **Close** goes back to the board. The agent goes on.
   - **Take control** sends your keys to this terminal, for example to answer a question in place.
   - **Open tab** closes the dialog and opens the agent's tab in its space. The board stays as it was.

## Filter the board

1. Type words into **Search space, repository, agent, terminal, message or #pr**. Every word has to match the space, repository, agent, terminal name, last message or question, or `#` and the number of the pull request.
2. Narrow it with the chips below the field: **Space**, **Repository** and **Machine**. A group appears once a card has a value for it, and a group with nothing chosen does not filter.
3. **Clear** removes the search and the chips.

The chips are kept for the window. The search is not.

## The chat tab

**Open as chat** in the tab menu of a Claude Code, GitHub Copilot CLI or Codex CLI pane (right-click the tab) opens an editor tab **Chat:** and the name of the pane. It shows the agent's session as a conversation:

| Part | Shows |
|---|---|
| **Prompt** | What you sent, as plain text |
| **Agent** | The answers, formatted. A link opens in your browser |
| **Thinking** | Folded to one line; click it to read |
| Tool call | Folded to one line with the tool and its argument, marked **running** until the result is there and **error** when it failed. Click it for the input and the result |

The view follows the newest message. Scroll up to read, and **Resume auto-scroll** follows again. A very long session shows only its newest messages and says **Older messages are not shown.**

<Screenshot src="chat-tab-dark.png" light="chat-tab-light.png" alt="The chat tab of a Claude Code pane: the prompt Why does the reconnect test fail on CI, a folded thinking line, a failed Bash call and the answer, with the prompt bar below" caption="The chat of an agent: prompt, thinking, a failed tool call and the answer (demo data, follows the site theme)." />

### Send a prompt from the chat

1. Type into **Send a prompt to this agent** at the bottom.
2. Press Enter or **Send**. The line next to it says what happened, for example **Sent. The agent is working.**

The chat takes no controller and the terminal runs on as it is. When the agent asks a question or waits for an approval, a note says **The agent waits for you** and **Show terminal** opens its pane so you can answer there. The chat tab closes with its pane.

## When something goes wrong

| What you see | What to do |
|---|---|
| An agent has no card | It has not reported yet, or its hooks are missing: install them under **Settings > Backend > Server**, then restart the agent. An agent on a machine that is not connected has no card either |
| A card shows no prompt and no answer | Only Claude Code, GitHub Copilot CLI and Codex CLI sessions are read. Others show their last message |
| **Something was typed into the terminal after the question** | The board no longer knows which dialog the terminal shows. Click the card, **Take control** and answer there |
| **The server on** … **is too old to take an answer here** | Update `poimen-server` on that machine, see [Install or update the server](/guide/remote-machines#install-or-update-the-server), or answer in the terminal |
| **The answer was not confirmed** | The connection was lost while the answer was on its way. Click the card to see what the terminal shows |
| A card stays in **Done** | Open the card or look at the agent's tab |
| **Open as chat** is missing in the tab menu | The pane does not run Claude Code, GitHub Copilot CLI or Codex CLI |
| **Waiting for the agent to report its session.** | The agent has not reported its session yet. It appears after its first hook report |
| **The conversation could not be read** | **Retry** reads it again |
| **The chat is unavailable: the server of** … **needs an update.** | Update `poimen-server` on that machine, see [Install or update the server](/guide/remote-machines#install-or-update-the-server) |
| **The agent waits at an approval or question; nothing was sent.** | Answer in the terminal first: **Show terminal** |
