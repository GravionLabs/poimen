# AGENTS.md

Generated text (docs, issues, commits, code) is written in US English.

## Rules

- **The backend owns state** (`poimen-server`).
  poimen never stores pane state of its own; snapshots from the backend are authoritative and events only invalidate them.
- **Non-destructive.**
  Closing a view or the app releases controllers and never ends a terminal.
  Taking over a controller requires an explicit user action.
  The only exceptions are those of [ADR 0014](docs/adr/0014-hibernate-idle-agents.md) (hibernating an idle agent) and [ADR 0041](docs/adr/0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md) (cleaning up a finished worker worktree).
- **Tests stay read-only.**
  Live tests (`#[ignore]`) may list and observe, never control, send input or create panes in the user's session.
- **Wire shapes** all live in the `poimen-protocol` crate.
- `poimen-server` is the only backend, there is one `poimen` binary, and shared code goes into `poimen-core` ([ADR 0042](docs/adr/0042-own-backend-one-poimen-binary-and-built-in-github-views-and-harnesses.md)).
- Cut a work branch from `release/next` and open its pull request into it; `main` only takes the release PR (`CONTRIBUTING.md`, "Releases").

## Verification

A session runs the tests of what it changed (Rust: `node ../scripts/gate.mjs test-dirs cargo nextest run <filter>` from `src-tauri`), format, lint and type check of the changed files, and `pnpm ratchets`.
The gate is `pnpm check:changed`; it and the full suites run in CI, not in a session.
