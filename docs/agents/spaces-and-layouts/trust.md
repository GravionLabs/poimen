# Trust

Read before you touch project trust, agent script trust or the schedule consent, or add a runner of project commands.

## Project trust

- One `trust::Sources` reads the project files once: hash, listed commands and layout all come from that read, so what was trusted is what runs.
- Any runner of setup, teardown, verify (the server, after a report or `terminal.verify`), commands or presets goes through `trust::gate` with the same `Sources`.
- `space.create` asks before it creates anything.

## Agent script trust

- `trustedScripts` is separate from `trustedProjects`: neither trusts the other, and user scripts need no trust.
- A broken entry trusts nothing.
- The app stores a trust only for a project script it saved (hash of the bytes written) or from the trust dialog of a run (hash of the read the dialog showed).
  The run passes that hash as `--expect-sha256`, so the runner refuses a later change.

## Schedule consent

- A plain hash is a trust without the consent; a save of other content drops the consent.
- Every change of a stored trust or a script file registers or removes the schedule on the local server.
  A reconcile at every session start covers changes made while the app was closed, with the local spaces only, never a remote one.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0040](../../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) "Agent scripts" ("Storage and trust") and "Limits and consent": trust per file and the schedule consent.
