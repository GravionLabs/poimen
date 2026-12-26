# Accounts and limits

poimen can start Claude Code with another login, shows how much of your usage limits is used, and keeps agents from running into a limit. It also lets the server end idle agents and resume them later. Everything here is optional; without settings, agents start with your usual login and nothing is held or ended.

## Accounts per agent

An account is a configuration directory of an agent CLI with its own login, for example a work and a private Claude subscription. poimen starts the agent with the directory in its variable (`CLAUDE_CONFIG_DIR` for Claude Code) and stores only the name and the directory, never a token. Of the built-in agents, only Claude Code takes an account.

<Screenshot src="settings-accounts-dark.png" light="settings-accounts-light.png" alt="Settings, page Accounts: the account Claude Code · work in ~/.claude-work with hooks installed, and the Add account dialog with the name personal and the directory ~/.claude-personal" caption="Adding a second Claude Code account (demo data, follows the site theme)." />

### Add an account

1. Open **Settings > Backend > Accounts** and choose **Add account**.
2. Enter a **Name**, for example `work`. The **Directory** follows the name (`~/.claude-work`); change it if you like.
3. Choose **Add and log in**. poimen creates the directory, installs its hooks there and opens a terminal that runs Claude Code with that directory.
4. Log in in that terminal.

The account is written to `accounts` in your settings, for example `{ "claude": [{ "name": "work", "dir": "~/.claude-work" }] }`, see [Settings](/guide/settings#agents). The hooks of each account directory appear in its row and in the table under **Settings > Backend > Server**.

### Start an agent with an account

1. Open **Start agent...** in a pane's menu, or **New pane**.
2. Pick the **Account**. **Default** is your usual configuration. The field appears only when the chosen agent has accounts.
3. Start the agent. Its tab tooltip names the account, and an agent resumed after [hibernation](#hibernate-idle-agents) keeps it.

### Remove an account

**Remove** in the account's row asks first, then takes poimen's hooks out of the directory and the account out of the settings. The directory and the login in it stay.

## The limit display

The status bar shows how much of your limits is used, for example `5h 38 % · 7d 21 %`, and the most used window when space is short. From 80 % it turns to the warning color. Its tooltip lists every account with each window, its use and its reset time, and the error of a reading that failed. The account is named in the status bar unless only the default Claude login of this computer has readings.

| Window | Means |
|---|---|
| `5h` | Claude's 5-hour window |
| `7d`, `7d Opus`, `7d Sonnet` | Claude's 7-day windows |
| `premium` | The monthly premium requests of your Copilot plan |
| `day budget`, `month budget` | A budget you set for opencode with `limits.budgets`, see [Settings](/guide/settings#agents) |
| `5h`, `7d` of `Codex default` | The 5-hour and 7-day windows of your default Codex CLI login |

- **Claude**: the server of this computer and of each connected machine asks for the limits of its accounts every 5 minutes, all of them while poimen is open and otherwise those with a running agent. A failed request keeps the last reading. It uses your Claude Code login (`<config directory>/.credentials.json`, else the Keychain on macOS) and asks `https://api.anthropic.com/api/oauth/usage`, the endpoint the Claude CLI uses; the token goes to that endpoint only and is never stored or logged. The endpoint is not a documented public API, so an account whose use it does not report is not shown.
- **Copilot**: poimen reads the premium requests from GitHub with the token of `gh auth token`, only on a computer that has the Copilot CLI.
- **Codex**: poimen asks nobody and reads no credential. Codex CLI writes its limits into its session file, and the server reads them there once a Codex agent on its computer is done with a turn. The status bar says for example `Codex default 5h 42 %`. The numbers are as old as that turn, and a window goes once its reset time passed. An account that uses an API key has none. Only the default login (`~/.codex`) is read. There is no pause and no stop for Codex.
- `usage.claude: false` hides the item. The limits are still read for the start gate and the pause.

From a shell, `poimen limits` (or `--json`) prints the same readings; agents get them through the MCP tool `limit_state`.

## The start gate

Near a limit, poimen does not start new agents on its own and asks before you do. A start is checked against the account it starts on:

| Who starts | What happens at the threshold |
|---|---|
| You, in the app (**Start agent...**, **New pane**, a task, an agent action, **Resume session...**) | **Start near the usage limit?** names the account, window, use and reset time, for example `Claude 5h at 86 %, resets 09:50`. **Start anyway** starts it, **Cancel** starts nothing |
| An agent, through [`start_agent`](/guide/mcp) or `prompt_agent` | Refused with the reason |
| A scheduled run | Skipped with the reason |
| A watched pull request | The prompt waits until the account is below the threshold |

The thresholds are `limits.startGate`: `fiveHour` (default 80) for the 5-hour window and `sevenDay` (default 85) for the 7-day windows, Copilot's premium requests and the opencode budgets (the 5-hour and 7-day windows of Codex count like Claude's):

```json
"limits": { "startGate": { "fiveHour": 80, "sevenDay": 85 } }
```

`sevenDay` also holds for the 7-day windows per model. Without a current reading (none, a failed one, or one older than 30 minutes) the start is allowed; for Codex the reading is as old as the last Codex turn. Templates, layouts and the resume of a hibernated agent are not checked.

## Pause at a limit

Running Claude agents can wait for a limit instead of failing at it. The pause is off by default.

1. Add `"limits": { "pause": { "enabled": true } }` to your settings.
2. Open **Settings > Backend > Server** and choose *Repair* or *Install hooks* for Claude Code, so the pause hook is written. Do this again after you change `enabled`.
3. Restart running Claude agents; an agent reads its hooks when it starts.

From 90 % of the 5-hour window (`fiveHour`) or 95 % of a 7-day window (`sevenDay`), a Claude agent waits before its next tool call or prompt and goes on by itself after the reset. Its tab, sidebar row and space header show a pause mark with the reset time, for example `paused until 09:50 (Claude 5h 92 %)`, and a note above its terminal says the same.

**Continue** in that note lets the agent go on now. It is not held again until that limit resets, unless the server restarts. To release all waiting agents, raise the percentages or turn the pause off; they go on within about 30 seconds. Without a current reading no agent waits.

## Stop before a limit

As a last resort, `"limits": { "signal": { "enabled": true } }` stops a working Claude agent just before the limit does: from 98 % of the 5-hour window (`fiveHour`) or 99 % of a 7-day window (`sevenDay`), poimen presses Esc in its terminal, once until that window resets. The unfinished turn can be lost and is not resumed by itself; the agent and its terminal stay. Other agents need an `interruptInput` in `harnesses` and a limit poimen can read; Codex CLI is never stopped.

## Hibernate idle agents

An agent that is done still holds memory. With `agents.hibernateAfter` set, the server ends the agent of a terminal that has been **done** for that many minutes and resumes its session when you come back. It is off by default (absent or `0`).

1. Add `"agents": { "hibernateAfter": 60 }` to your settings (minutes).
2. Leave the agent. After the time, its row says **hibernated** and the terminal is back at its shell prompt.
3. Open its tab for input. The first client that controls the terminal makes the server type the resume command, and the session goes on. Watching it read-only does not resume it.

The server types the harness's `exitInput` (`/exit` for the built-in harnesses) into the terminal and remembers the agent and its session. The terminal and its shell are never closed. A hibernated row does not count as waiting or unread, and any later report of the agent ends the hibernation. One resume happens per hibernation; when the resumed agent does not report within 30 seconds, the hibernation ends, the shell stays at its prompt and one notification says **Resume failed**. Codex CLI reports only when a turn begins: its hibernation ends as soon as the resume command is typed, without that notice, and it shows a status again with your first prompt. An agent is hibernated only when all of this holds:

- Its harness defines how to exit and how to resume (`exitInput` and `resumeArgs`). Claude Code, GitHub Copilot CLI, opencode and Codex CLI do by default.
- Codex CLI only once its hooks reported in that terminal. Codex runs a hook only after you trusted it there; until then it reports just **done**, and poimen leaves it running.
- It reported its session and has been **done** for the set time. An agent that works, is blocked or has an error is not touched.
- No client controls its terminal: a tab you have open for input, in poimen or the `poimen` console, keeps it running. No text waits in its prompt bar, and nothing was typed into it after it finished. It is hibernated again after its next done and the idle time.

A terminal whose process ended while the server was down says **ended, can resume** and resumes the same way, see [Terminals](/guide/terminals).

## When something goes wrong

| What you see | What to do |
|---|---|
| **Add account** is disabled | No agent takes an account. Only Claude Code does by default |
| **The account** … **is added, but its login did not start** | Open a terminal and run `CLAUDE_CONFIG_DIR=<dir> claude` to log in |
| No limits in the status bar | `usage.claude` is off, or no account has a reading yet. Hover the item, when it is there, for the error of the last request |
| An agent started at a limit without a question | There was no current reading; the start gate allows it then |
| A Claude agent is not paused | Install the Claude Code hooks again after turning on `limits.pause`, then restart the agent. An agent started with another login than its account is never held |
| An agent waits and you need it now | **Continue** in the note above its terminal |
| An agent is not hibernated | Check the list above: a harness without `resumeArgs`, a tab open for input or text typed after done keeps it running |
| The notification center says **Resume failed** | The shell stays at its prompt. Start the session yourself with **Resume session...** in the pane's menu, see [Agents](/guide/agents#prompts-and-starting-agents) |
