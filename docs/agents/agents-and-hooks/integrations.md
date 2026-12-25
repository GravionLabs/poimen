# Codex, Copilot, Gemini and opencode

Read before you touch the hook integration of one of these agents.

## Codex

- Nothing in Codex emits OSC 7501, so it reports through `notify` and its hooks.
  Checked against the source of Codex CLI 0.174.0 (tag `rust-v0.174.0`); no `codex` binary was run.
- `notify` passes its JSON as the last argument, the hooks pass it on stdin.
- Codex runs a hook it did not ship only after the user trusted it in Codex.
  poimen never writes that trust, so the hooks report only once the user accepted them.
- `notify` holds one program, so a `notify` of the user or of the other channel is never replaced; `hooks` written as inline tables is refused the same way.
- The installer edits `config.toml` with `toml_edit`, so the user's keys, hooks and comments stay.
- Codex runs `SessionStart` when the first turn begins (read in the source at tag `rust-v0.180.0`; no `codex` binary was run), so nothing reports after `codex resume <id>` until the user sends a prompt: a hibernation ends once that line is typed, with no wait for a report.
- Because of the trust rule, `notify` alone reports `done` and nothing reports `gone`: a Codex terminal is hibernated only after a status other than `done` from `codex` (a hook) is in its status history, which starts empty after a server restart.
- That `/exit` ends the Codex TUI and `SessionEnd` then reports was read from the source, not seen running.
- Transcripts, tokens and the model of Codex are not read, and it has no MCP entry.

## Copilot CLI

- Hook payloads come in camelCase or PascalCase/snake_case, and the event from the payload or the command line.
- In a folder it does not trust, `copilot -i <prompt>` asks before the session exists, but keeps the prompt and submits it after the answer (checked with 1.0.114), so the start needs no wait.
  poimen never writes `~/.copilot/config.json` or marks folders trusted.
  `/tmp` folders show no question; check again when Copilot changes its start.

## Gemini CLI

- Status only, no transcripts.
- The harness is offered only when the binary is found and is not seeded (ADR 0022).
- It was written against Gemini CLI 0.72.0 and not yet run against an installed `gemini`.

## opencode

- Checked with opencode 1.18.3: it has no OSC 7501 report and no command hooks, so the installer writes a plugin of our own.
  opencode reads `~/.config` on every platform.
- A file with the plugin's name but without our marker line is refused.
  `status` accepts only the current plugin text with an existing binary, so an older plugin shows as a repair.
- A subagent's session reports only its questions.
- `session.idle` did not come in a live `opencode run`; the idle `session.status` did.
