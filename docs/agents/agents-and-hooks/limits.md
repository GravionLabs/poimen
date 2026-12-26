# Limits: pause, signal, quota and budgets

Read before you touch the pause hook, the signal, the Copilot quota, reported limits, the limits of Codex or API-key budgets.

## Pause hook

- It is an entry of its own beside the status hooks; a changed `limits.pause` makes the status `partially installed`, so the app offers Repair.
- No reading, no server or no answer in time lets the agent go at once, with a line in `hooks.log`.
- A terminal on another login (`CLAUDE_CONFIG_DIR`) than its account is never held.
- A paused terminal without a poll is dropped after 100 s: the hook was killed.
- A release holds until the held window resets, whatever other window reaches its threshold meanwhile.
  It is in memory, so a server restart holds again.

## Signal

- It types `interruptInput` without Enter and sends no process signal, once per terminal and window until the window resets.
- An agent the user released is interrupted too.
  A paused terminal, an OSC 7501 status and a Claude session of another login are not touched.
- With the pause on, a new server interrupts no Claude agent for 45 s, until the holding hooks have asked again.
- `interruptInput` is Esc for `claude` and `codex`; the signal does not act on Codex (ADR 0033).
  `copilot` and `opencode` want two presses and `gemini` is not verified, so they have none.

## Copilot quota

- The endpoint `copilot_internal/user` is undocumented: an unexpected shape, an `entitlement` of 0, no `gh` or no login is an error and no window.
- The token of `gh auth token` is reused in memory for an hour, so an idle server does not start `gh` at every poll.
  A revoked token is noticed by the 401; after a switch of the `gh` account the old one's quota shows until the hour is over.
  It is asked only on a machine with `~/.copilot` or a running Copilot agent.
- Named Copilot accounts stay unmapped.
- The monthly window uses the `sevenDay` thresholds; there is no pause (no blocking hook), and a signal only with an `interruptInput` of the user.

## Codex

- The shape of the `rate_limits` line was read in the source of `openai/codex` at `rust-v0.180.0`; no `codex` binary was run.
- A session file is located once per terminal and session, so the new file of a rolled back thread is not followed until the session changes; the reading then ages past the start gate's 30 minutes.

## Reported limits

- `report limits` does not look at `CLAUDE_CONFIG_DIR`, so a runner on another login passes `--account`.

## API-key budgets

- A fork copies completed messages with their cost under new ids, so the plugin counts only a message it saw before it completed.
- At most 2000 message ids of a period are kept; beyond that the completion time decides what was already counted.
- A config that does not parse keeps the last budgets and drops no sum.
- Budgets use the `sevenDay` thresholds of the start gate and the signal.
  A start counts for the provider before `/` of its model; without a model it is not gated.
  `start_agent` over MCP and scheduled commands are refused; agent scripts and `prompt_agent` of a running opencode are not gated.
- A running opencode counts for the provider of its last reported message, so it is unmapped before the first one.
- There is no pause (no blocking hook), and a signal only with an `interruptInput` of the user.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0033](../../adr/0033-limit-aware-pause-per-harness-account.md): limit-aware pause of agents per harness account.
