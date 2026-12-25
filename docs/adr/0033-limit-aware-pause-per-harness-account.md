# ADR 0033: Limit-aware pause of agents per harness account

- Status: Accepted (owner decision 2026-12-17)
- Date: 2026-12-06
- Issues: #1508, Feature #1507; decides the questions for #1509–#1514
- Builds on: [ADR 0014](0014-hibernate-idle-agents.md) (hibernation of idle agents), [ADR 0031](0031-accounts-per-agent-provider.md) (accounts per agent provider), [ADR 0003](0003-own-terminal-backend-without-herdr.md) (hook-reported agent status), [ADR 0009](0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md) (terminals that outlive the app)

## Context

poimen shows the Claude 5-hour and 7-day usage windows in the status bar.
The reading comes from the OAuth usage endpoint (#784): `poimen-core/src/usage.rs` asks `https://api.anthropic.com/api/oauth/usage` and the app polls it through `src/app/core/claude-limits.ts`.
Nothing acts on the reading.
An agent that runs into a limit stops with an error in its terminal, and the user finds out late, sometimes after a long run has already failed mid-task.

No decision records how limits are read per account, how agents are gated or paused, or where that state lives.
The hooks that poimen-server installs for Claude Code (`poimen-server/src/claude.rs`) are status-only: they report `working`, `blocked` and `done` and never answer the harness, so they cannot hold an agent back.
A pause needs a hook that blocks and answers.

The sprint findings in #1507 are the input of this ADR.
The owner asked for the decision on the limit source, the stages, the state and the cross-harness question before any code exists.

## Decision

poimen pauses agents before a harness account runs out of its limit, in three stages, and reads each account's limit from one interface.

### Limit source interface

Every reading is one record:

```
{ account, window, utilization, resetsAt }
```

- `account`: the harness account (ADR 0031: a config directory per account, no token stored by poimen).
- `window`: the named window (`five_hour`, `seven_day`, and the per-model windows the endpoint reports).
- `utilization`: the used share, `0..1` (the endpoint's value; `to_percent` in `usage.rs` converts it for display).
- `resetsAt`: the time the window resets, as the source reports it.

The reader lives in `poimen-core`, next to `usage.rs`, so the server, the TUI and the app read the same shape.
The server keeps the latest reading per account in memory and sends it to clients as a snapshot; an event only tells a client to read again (the backend owns state, `AGENTS.md`).

### Mapping a pane to an account

A terminal maps to an account through its harness and its account setting (ADR 0031).
A terminal of Claude without an account is on the default login, the account named `default` (`~/.claude`, no `CLAUDE_CONFIG_DIR`); it gets readings like a named account (amended in #1509).
A terminal whose harness has no account, or whose account has no config directory, is unmapped: it is never gated and never paused, and the UI says so.
The default login of a harness other than Claude stays unmapped until its source exists (#1514).
Amendment (#1514): the default Copilot login is mapped; its source is the premium request quota of GitHub, its monthly window uses the 7-day thresholds, and a reading names its harness.
Named Copilot accounts stay unmapped.
Amendment (#1809): a budget of the user (`limits.budgets`) is a source too: the costs opencode reports per message add up per provider and day or month, kept in `spend.json` beside `server.json`, and are a window of the account `opencode`/`<provider>`; no stage acts on it yet.
Amendment (#1847): the start gate and the signal stage act on it with the 7-day thresholds; a start is on the provider of its model, a running opencode on the one of its last reported message, and there is no pause for it.
Amendment (#2579): the default Codex login is mapped for the start gate. Its source is the session file of Codex CLI, read after a turn: no request and no credential. There is no pause and no signal for it, and named Codex accounts stay unmapped.
The mapping is computed by the server when the terminal starts; it is not stored in the pane itself.

### Stages and default thresholds

Three stages, each one tighter than the one before:

1. **Start gate.** Starting a new agent or a new turn in a space of an account above its threshold asks for a confirmation that shows the window and its reset time. It never blocks silently.
   Amendment (#1510): MCP `start_agent` and scheduled runs have nobody to ask, so they are refused with the reason instead of confirmed; without a valid reading (none, an error, older than 30 minutes) they start and it is logged.
2. **Pause at a turn boundary.** A running agent is paused when its turn ends: the server holds the next prompt, the agent process is kept, and the terminal shows the pause and the reset time. This is the normal path; no turn is cut in the middle.
   Amendment (#1511): the hook waits before the next tool call or prompt, so an agent in one long turn is held too, and its status stays `working`; off by default (`limits.pause.enabled`).
   No valid reading, no server or an agent of another login: it is not held.
3. **Signal as last resort.** When the account is above its hard threshold and the agent is still working, the server sends the harness's interrupt signal. It is the only stage that can lose an unfinished turn, so it is off by default and needs an explicit setting.

Default thresholds, per window, as a share of `utilization`:

| Window | Start gate | Pause at turn boundary | Signal (off by default) |
|---|---|---|---|
| 5-hour | 80 % | 90 % | 98 % |
| 7-day | 85 % | 95 % | 99 % |

All thresholds are settings; the defaults above are a starting point the owner can change before #1509 ships.

### Hook versus signal per harness

- **Claude Code.** A pause at a turn boundary needs a blocking hook (a `PreToolUse` or `UserPromptSubmit` hook that answers "hold"), because the status hooks poimen installs today only report. The hook installation gains such a hook behind the pause setting; without it, Claude Code gets stages 1 and 3 only.
- **Other harnesses.** Harnesses without a blocking hook get the start gate, and the signal stage only when the harness defines how to interrupt. Stage 2 is not offered for them.

The signal stage is the same for every harness: the interrupt input the harness defines, sent at the prompt of a running agent.
The server never sends a kill signal to a process (non-destructive rule, `AGENTS.md`).

### Where the state lives and how it reaches remote machines

- The readings and the pause state live in `poimen-server`, in memory, with the paused terminals in `server.json` so a server restart keeps a pause.
  Amendment (#1511): nothing goes to `server.json`; the waiting hook is the durable part, and its next poll sets the mark of the terminal again.
- A remote machine (ADR 0008) runs its own server, so its readings come from its own account: the local server does not read a remote account's usage and does not forward a local reading there.
- A remote terminal is gated by the server that runs it.
  The app shows its pause through the snapshot of that machine.

### Relation to hibernation (ADR 0014)

A paused agent is a hibernation candidate: it is at a turn boundary, its status is `done`, and nothing is lost by ending its process, which is the situation ADR 0014 defines.
Hibernation stays off by default and keeps its own safety rules.
A pause never hibernates an agent by itself.
The server may hibernate a paused agent only when the hibernation setting is on and the agent meets all of ADR 0014's rules; the resume then happens on the first controller attach, not when the limit resets, so a pause does not wake agents on a timer.

### Fallback reading

Amendment (#1509): the first source is the usage endpoint only.
`rate_limit_event` from stream-json is not read yet: poimen sees no stream-json today, because its terminals run interactive sessions, and a later PBI decides how a runner reports it.
Amendment (#1798): a runner reports it with `poimen-server report limits`; the reading stands for its window until the endpoint is read after it.
The server polls the endpoint per account every 5 minutes while the account is in use (a running agent of it, or a connected client), doubles the wait up to 30 minutes after a 429 or a network error, and keeps the last reading when a request fails.

When no session reports a reading (no stream-json event yet, or a harness that reports none), the server reads the existing OAuth usage endpoint (#784).
The fallback is the endpoint and not a Haiku probe: the endpoint exists, costs no tokens and is tested, while a probe spends a turn of the very account it is meant to measure.

### Sources weighed

- **`rate_limit_event` in stream-json.** The harness reports a reading in the output of a run it owns. It is current for that run and needs no extra request, but it arrives only while a run is open, so it cannot gate a start, and it is only as complete as the harness makes it.
- **The usage endpoint.** It answers for the account at any time, so it gates starts and drives the status bar. It is one request per poll and depends on an OAuth credential that the account's config directory already holds.

Decision: the usage endpoint is the source for the start gate and the status bar; a stream-json reading, when present, updates the same record for the run it came from and overrides the endpoint only for that run's window.

### Options considered

- **Stop at the limit and do nothing else.** This is today's behavior: the agent fails with an error. Rejected; the user loses a turn they could have prevented.
- **Gate starts only.** Simple, and enough for short tasks, but a long run started below the threshold can still cross it. Kept as stage 1, not the whole answer.
- **Cut every running agent at the threshold (signal first).** Loses unfinished turns. Rejected as the default; kept as stage 3, off by default.
- **Probe with Haiku for a reading.** Spends a turn of the account. Rejected in favor of the endpoint.
- **Move a paused run to another harness.** Would pick up another account's limit and another agent's context. Rejected by default; see below.

### Moving a paused run to another harness

A paused run stays on its harness and its account.
Moving a run to another harness is not part of this decision: the default is no, and a later ADR would have to decide it, because the transcript and the tools do not carry over.

## Consequences

- Five follow-up PBIs (#1509–#1514) build the reader, the gate, the pause, the hook and the state. They are refined after this ADR is accepted.
- The Claude hook installation gains a blocking hook behind a setting, a change to the hook shape that `poimen-protocol` must carry with a parsing test (protocol drift rule).
- The server keeps a new in-memory state and a paused record in `server.json`; each wire shape lands in `poimen-protocol`.
- The defaults are a starting point. They change only through a setting and a note in this ADR.

## Open questions for the owner

- Accept the default thresholds above, or name others per window.
- Accept that the signal stage (3) stays off by default and needs an explicit setting.
- Accept that a paused run never moves to another harness (default: no).
