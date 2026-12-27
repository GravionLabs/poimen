# AGENTS.md

Rules every task needs, for humans and coding agents.
Generated text (docs, issues, commits, code) is written in US English.
An agent does not edit this file to add a rule: it writes the rule under "Suggested AGENTS.md additions" in the pull request, and a person decides.

## Read before

An area file in `docs/agents/` is an index: read it, then the topic files whose condition applies.

- Before changing `poimen-server`, `poimen-client`, `poimen-protocol`, `poimen-pty-host`, `poimen-core` or the `Backend` trait, read `docs/agents/backend-and-server.md`.
- Before changing the TUI, the CLI, `poimen attach` or `poimen mcp`, read `docs/agents/console.md`.
- Before changing space creation, layouts, templates, the project file, worktrees or trust, read `docs/agents/spaces-and-layouts.md`.
- Before changing user settings, import/export, color schemes, sounds or accounts, read `docs/agents/settings.md`.
- Before changing machines, SSH, actions on remote spaces, Windows as a target or the phone app, read `docs/agents/remote-machines.md`.
- Before changing agent hooks, integrations, harnesses, agent actions or run badges, read `docs/agents/agents-and-hooks.md`.
- Before changing the GitHub views, the `gh` client, the task picker, Azure DevOps, bots or agentic workflows, read `docs/agents/github.md`.
- Before changing transcripts, the Flow tab, token totals, `run.events` or the Runs view, read `docs/agents/transcripts-and-runs.md`.
- Before changing the Changes tab, line comments, findings or fetch/pull, read `docs/agents/changes-and-git.md`.
- Before changing the app shell, tab layout, terminal search, sidebar order, space panel, board, first-run setup, plugins or browser pane, read `docs/agents/frontend.md`.
- Before changing UI, read `node_modules/@gravionlabs/helix-ui/styleguide/STYLEGUIDE.md`, then `docs/STYLEGUIDE.md`.
- Before changing the updater or `site/`, read `docs/agents/release-and-site.md`.
- Before changing workflows, Renovate, security settings, macOS signing or the release steps, read `docs/agents/ci-and-releases.md`.
- Before adding or reviewing a test, read `docs/agents/tests.md`.
- Before changing a file in `docs/agents/`, or when your change makes a note there wrong, read `docs/agents-md-refs/notes.md`.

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

```sh
pnpm check && pnpm lint && pnpm format:check && pnpm test && pnpm build
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && node ../scripts/gate.mjs test-dirs cargo nextest run && cargo test --doc
pnpm ratchets
```

A session runs the tests of what it changed, format, lint and type check of the changed files, and `pnpm ratchets`; the gate and the full suites run in CI, not in a session.
The gate is `pnpm check:changed` (`pnpm check:changed [base]` for another base than `origin/release/next`).
Run it here only when the change is about these checks themselves or a person asks for it, once and never two at the same time.
When a check of the pull request fails, run that test or step here before you push the fix.
Run `pnpm ratchets` alone and before build and tests; a fix only a ratchet asked for needs it and the touched tests, not the full suite again.
