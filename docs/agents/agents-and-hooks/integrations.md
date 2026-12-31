# Codex, Copilot, Gemini and opencode

## Codex

- Nothing in Codex emits OSC 7501 (read in its source; no `codex` binary was run), so it reports through `notify` and its hooks.
- `notify` passes its JSON as the last argument, the hooks pass it on stdin.
- `notify` holds one program, so a `notify` of the user or of the other channel is never replaced; `hooks` written as inline tables is refused the same way.
- That Codex runs `SessionStart` when the first turn begins was read in the source at tag `rust-v0.180.0` (no `codex` binary was run); a hibernation ends once the resume line is typed, with no wait for a report.
- Until the user trusted the hooks in Codex, `notify` alone reports `done` and nothing reports `gone`: a Codex terminal is hibernated only after a status other than `done` from `codex` (a hook) is in its status history, which starts empty after a server restart.
- That `/exit` ends the Codex TUI and `SessionEnd` then reports was read from the source, not seen running.
- The hooks of Codex report no model.

## Copilot CLI

- Hook payloads come in camelCase or PascalCase/snake_case, and the event from the payload or the command line.
- In a folder it does not trust, `copilot -i <prompt>` asks before the session exists, but keeps the prompt and submits it after the answer (checked with 1.0.114), so the start needs no wait.
  poimen never writes `~/.copilot/config.json` or marks folders trusted.
  `/tmp` folders show no question; check again when Copilot changes its start.

## Gemini CLI

- Status only, no transcripts.
- The harness is offered only when the binary is found and is not seeded (ADR 0022).

## opencode

- Checked with opencode 1.18.3: it has no OSC 7501 report and no command hooks, so the installer writes a plugin of our own.
  opencode reads `~/.config` on every platform.
- A file with the plugin's name but without our marker line is refused.
  `status` accepts only the current plugin text with an existing binary, so an older plugin shows as a repair.
- A subagent's session reports only its questions.
- `session.idle` did not come in a live `opencode run`; the idle `session.status` did.
