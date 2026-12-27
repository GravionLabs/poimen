# AGENTS.md

Guidance for humans and coding agents working in this repository.
Generated text (docs, issues, commits, code) is written in US English.

## What this is

poimen coordinates AI coding agent sessions: a Tauri + Angular app (`src/`, `src-tauri/`) and a console client (`poimen`), both clients of `poimen-server`, which owns terminals, spaces and tabs.
Crates: `src-tauri/crates/`; site: `site/`; decisions: `docs/adr/`.

## Areas

How each area works and which ADRs bind it is in `docs/agents/`.
Read the file before you touch the area.
An area file is an index: one line per topic with its reading condition, and the topics live in `docs/agents/<area>/<topic>.md`.
**A note goes to the topic file of its area only for what the code, a test or an ADR does not show**: a reason, a pitfall, a measurement, a decision without an ADR.
No change log, no "added X", no issue or PR numbers (they belong in the PR); a note that restates a type, a file name, a call path or a rule that a check enforces is not written.
When a change makes a note wrong, fix or delete it.
This file stays at most 8000 characters (a ratchet checks).

- `backend-and-server.md`: before you touch `poimen-server`, `poimen-client`, `poimen-protocol`, `poimen-pty-host`, `poimen-core` or the `Backend` trait.
- `console.md`: the TUI, the CLI, `poimen attach`, `poimen mcp`.
- `spaces-and-layouts.md`: space creation, layouts, templates, the project file, worktrees, trust.
- `settings.md`: user settings, import/export, color schemes, sounds, accounts.
- `remote-machines.md`: machines, SSH, actions on remote spaces, Windows as a target, phone app.
- `agents-and-hooks.md`: agent hooks, integrations, harnesses, agent actions, run badges.
- `github.md`: the GitHub views, the `gh` client, the task picker, Azure DevOps, bots, agentic workflows.
- `transcripts-and-runs.md`: transcripts, Flow tab, token totals, `run.events`, the Runs view.
- `changes-and-git.md`: the Changes tab, line comments, findings, fetch/pull.
- `frontend.md`: app shell, tab layout, terminal search, sidebar order, space panel, board, first-run setup, plugins, browser pane.
- `release-and-site.md`: the updater and `site/`.
- `ci-and-releases.md`: workflows, Renovate, security settings, macOS signing.
- `tests.md`: before you add or review a test; the revert question, test directories.

## Rules

- **The backend owns state** (`poimen-server`).
  poimen never stores pane state of its own; snapshots from the backend are authoritative and events only invalidate them.
- **Non-destructive.**
  Closing a view or the app releases controllers and never ends a terminal.
  Taking over a controller requires an explicit user action.
  One exception, off by default: the server may stop an idle agent process (status `done` for the set time, harness with `exitInput` and `resumeArgs`, known session id) and resume its session on the first controller attach; the terminal itself is never ended (ADR 0014).
  A second one, on by default: the server closes the workers' terminals of a worktree `start_agent` created and removes it once its work is over and nothing would be lost (ADR 0041).
- **Tests stay read-only.**
  Live tests (`#[ignore]`) may list and observe, never control, send input or create panes in the user's session.
- **Protocol drift.**
  The server protocol is versioned (`PROTOCOL_VERSION`).
  Keep all wire shapes in the `poimen-protocol` crate.

## UI style guide

Before changing UI, read the base guide `node_modules/@gravionlabs/helix-ui/styleguide/STYLEGUIDE.md`, then [`docs/STYLEGUIDE.md`](docs/STYLEGUIDE.md), which lists poimen's rules (buttons, tooltips, context menus, dialogs, feedback) and deviations; read a deep-dive file of the base when its condition applies.
Both are binding: a deviation needs a reason in the PR description.
Feedback and interaction rules: [Helix UX rules](https://github.com/GravionLabs/helix/blob/main/docs/UX-RULES.md).

## Decisions

Each area file names the ADRs of its area under `## Decisions` (all ADRs: `docs/adr/`).
These hold for every change:

- Frontend: Angular 22 and helix-ui ([ADR 0001](docs/adr/0001-frontend-stack.md)).
- Own backend `poimen-server`, the only one; one `poimen` binary; tabs and splits owned by the server, shared code in `poimen-core` ([ADR 0042](docs/adr/0042-own-backend-one-poimen-binary-and-built-in-github-views-and-harnesses.md)).

## Verification

```sh
pnpm check && pnpm lint && pnpm format:check && pnpm test && pnpm build
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && node ../scripts/gate.mjs test-dirs cargo nextest run && cargo test --doc
pnpm ratchets
```

A session runs the tests of what it changed, format, lint and type check of the changed files, and `pnpm ratchets`; the gate and the full suites run in CI, not in a session.
The gate is `pnpm check:changed` (`pnpm check:changed [base]` for another base than `origin/release/next`): it runs only what the changed paths need (`scripts/changed-paths.json`, as in CI).
Run it here only when the change is about these checks themselves or a person asks for it, once and never two at the same time.
When a check of the pull request fails, run that test or step here before you push the fix.

`pnpm ratchets` (`scripts/ratchets/`) runs checks with a baseline that may only shrink: files over 800 lines, real-time waits and unnumbered skips in tests, paths named in the notes that do not exist, and the size of this file.
When one fails, fix the cause (split the file, wait on a condition, correct the path, move text to `docs/agents/`); never add to a baseline by hand.
When you fixed entries, `pnpm ratchets --prune` lowers the baselines (it never adds or raises one).
Run it alone and first (it takes seconds, no build): after a change near a limit, before build and tests; a fix only a ratchet asked for needs `pnpm ratchets` and the touched tests, not the full suite again.

## CI and releases

- `GravionLabs/ci` (workflows and actions) is referenced at the major tag `@v1`, never `@main` or a branch; Renovate pins no digest of it.
- Third-party actions are pinned to a commit SHA with the version as a comment (`@<sha> # v1.15.0`); Renovate updates them.
  Details: `docs/agents/ci-and-releases/dependencies-and-security.md`.
- Manual acceptance: [`docs/manual-acceptance.md`](docs/manual-acceptance.md) is the checklist per OS and package (macOS `.dmg`; Windows `-setup.exe` and `.msi`; Linux `.deb`, `.rpm` and `.AppImage`) that CI cannot run.
  The test is done by hand beside the release PR, not as a gate before it (owner decision 2026-11-07), with `tauri dev` on `release/next`; no pre-release is built for it (owner decision 2026-12-07), package items run on the published release; no `release-test` issue is created per milestone anymore.
  A gap does not block the release PR; it becomes a bug.
- Work is integrated on `release/next`: every PBI branch is cut from it and its PR targets it (squash); `main` only receives the release PR (merge commit).
  `release.yml` versions with GitVersion, writes `CHANGELOG.md` with git-cliff and tags `v<version>`.
  `CONTRIBUTING.md` "Releases" has the rules.
- Release flow (the manual test, the release PR): `docs/agents/ci-and-releases/release-flow.md`.
