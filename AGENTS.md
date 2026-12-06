# AGENTS.md

Guidance for humans and coding agents working in this repository.
Generated text (docs, issues, commits, code) is written in US English.

## What this is

poimen coordinates AI coding agent sessions: a Tauri + Angular app (`src/`, `src-tauri/`) and a console client (`poimen`), both clients of `poimen-server`, which owns terminals, spaces and tabs.
Crates: `src-tauri/crates/`; site: `site/`; decisions: `docs/adr/`.

## Areas

How each area works is in `docs/agents/`.
Read the file before you touch the area.
**Notes on a change go to the area file, not to this one**: this file stays under 12 KB (a ratchet checks).

- `backend-and-server.md`: before you touch `poimen-server`, `poimen-client`, `poimen-protocol`, `poimen-pty-host`, `poimen-core` or the `Backend` trait.
- `console.md`: the TUI, the CLI, `poimen attach`, `poimen mcp`.
- `spaces-and-layouts.md`: space creation, layouts, templates, the project file, worktrees, trust.
- `settings.md`: user settings, import/export, color schemes, sounds.
- `remote-machines.md`: machines, SSH, actions on remote spaces.
- `agents-and-hooks.md`: agent hooks, integrations, harnesses, agent actions, run badges.
- `github.md`: the GitHub views, the `gh` client, the task picker.
- `transcripts-and-runs.md`: transcripts, Flow tab, token totals, `run.events`, the Runs view.
- `changes-and-git.md`: the Changes tab, line comments, findings, fetch/pull.
- `frontend.md`: app shell, tab layout, terminal search, sidebar order.
- `release-and-site.md`: the updater and `site/`.
- `ci-and-releases.md`: workflows, Renovate, security settings, macOS signing.
- `tests.md`: before you add or review a test; the revert question, test directories.

## Rules

- **Docs: one sentence per line** in `README.md`, `AGENTS.md` and `docs/agents/` (the rendered text does not change), so two changes to one paragraph do not conflict.
- **The backend owns state** (`poimen-server`).
  poimen never stores pane state of its own; snapshots from the backend are authoritative and events only invalidate them.
- **Non-destructive.**
  Closing a view or the app releases controllers and never ends a terminal.
  Taking over a controller requires an explicit user action.
  One exception, off by default: the server may stop an idle agent process (status `done` for the set time, harness with `exitInput` and `resumeArgs`, known session id) and resume its session on the first controller attach; the terminal itself is never ended ([ADR 0014](docs/adr/0014-hibernate-idle-agents.md)).
  A second one, on by default: the server closes the workers' terminals of a worktree `start_agent` created and removes it once its work is over and nothing would be lost ([ADR 0027](docs/adr/0027-remove-the-worktrees-of-finished-workers.md)).
- **Tests stay read-only.**
  Live tests (`#[ignore]`) may list and observe, never control, send input or create panes in the user's session.
- **Protocol drift.**
  The server protocol is versioned (`PROTOCOL_VERSION`).
  Keep all wire shapes in the `poimen-protocol` crate, each with a parsing test.

## UI style guide

Before changing UI, read the base guide `node_modules/@gravionlabs/helix-ui/styleguide/STYLEGUIDE.md`, then [`docs/STYLEGUIDE.md`](docs/STYLEGUIDE.md), which lists poimen's rules (buttons, tooltips, context menus, dialogs, feedback) and deviations; read a deep-dive file of the base when its condition applies.
Both are binding: a deviation needs a reason in the PR description.
Feedback and interaction rules: [Helix UX rules](https://github.com/GravionLabs/helix/blob/main/docs/UX-RULES.md).

## Decisions

- Frontend stack: Angular 22 and helix-ui, and when a component goes to helix-ui ([ADR 0001](docs/adr/0001-frontend-stack.md)).
- Color schemes: bundled and imported schemes, a derived chrome and the `colorSchema` setting ([ADR 0002](docs/adr/0002-color-schemes.md)).
- Own terminal backend `poimen-server`, the only one (herdr removed, #174); agent status from Claude Code and Copilot hooks (proposed, [ADR 0003](docs/adr/0003-own-terminal-backend-without-herdr.md)).
- GitHub views and agent harnesses native in poimen; the herdr plugin integration (ADR 0004) is removed (accepted, [ADR 0005](docs/adr/0005-github-views-and-agent-harnesses.md)).
- poimen console with herdr scope: one `poimen` binary (TUI and CLI), tabs and splits owned by poimen-server, shared code in `poimen-core`; supersedes ADR 0003 in part (proposed, [ADR 0006](docs/adr/0006-poimen-console-with-herdr-scope.md)).
- Plugin system with a sandboxed worker and view contexts; supersedes ADR 0005's "no plugin system now" in part (proposed, [ADR 0007](docs/adr/0007-plugin-system-with-sandboxed-worker-and-view-contexts.md)).
- Remote machines over `poimen-server stdio` through SSH, no open port and no stored secret (proposed, [ADR 0008](docs/adr/0008-remote-machines-over-ssh.md)).
- Terminals owned by a stable `poimen-pty-host` per terminal, so a server update or crash keeps them (accepted, [ADR 0009](docs/adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md)); an outdated server restarts without a confirmation when nothing is lost (#1293).
- Shells in a terminal panel at the bottom of the app by default, agents in editor tabs; the placement (`editor`/`panel`) is a server-owned tab field, splits stay (proposed, [ADR 0010](docs/adr/0010-terminal-panel-for-shells-in-the-app.md)).
- Named layouts: `layouts[]` in the user config (shape of ADR 0006), referred to by templates; old keys keep working (proposed, [ADR 0011](docs/adr/0011-named-layouts-referenced-by-templates.md)).
- MCP server for agent sessions: `poimen mcp` over `poimen-client`; writes are free in the caller's own space, any other space needs a confirmation in the app (proposed, [ADR 0012](docs/adr/0012-mcp-server-for-agent-sessions.md)).
- Install `poimen-server` on a machine from the app after a confirmation, over the ssh connection, checksum verified; amends ADR 0008 (proposed, [ADR 0013](docs/adr/0013-install-poimen-server-on-a-machine-from-the-app.md)).
- Hibernate idle agents: the server stops the agent of an idle `done` terminal and resumes it on attach, off by default (proposed, [ADR 0014](docs/adr/0014-hibernate-idle-agents.md)).
- poimen hosts the sessions of scripted runs: one `poimen-client` operation, interactive sessions, JSON-line records, permissions as ADR 0012 (accepted, [ADR 0016](docs/adr/0016-poimen-hosts-the-sessions-of-scripted-runs.md)).
- Scoped write grant, lead runs and `wait_any`; amends ADR 0012 (proposed, [ADR 0018](docs/adr/0018-scoped-write-grant-and-lead-runs-for-orchestration.md)).
- Agent scripts: Markdown with frontmatter, print mode, listed tools only, trust per file, runner GravionLabs/agent-scripts (proposed, [ADR 0019](docs/adr/0019-agent-scripts-format-and-runner.md)).
- Triggered runs of agent scripts: `poimen-server` schedules them, limited tools (accepted, [ADR 0020](docs/adr/0020-triggered-runs-of-agent-scripts.md)).
- MCP `2026-07-28`: tasks, events (push of #1182), skills, opt-in (accepted, [ADR 0021](docs/adr/0021-mcp-2026-07-28-and-its-extensions.md)).
- First-run setup: six skippable local steps, no telemetry or network call of its own, state in UI state; keeps `seed_space_defaults`, absorbs the first hooks offer (accepted, [ADR 0022](docs/adr/0022-first-run-setup-without-network-calls.md)).
- Space panel on the right: Files, Changes and Checks of the active space; the pane editor keeps its tree, both trees are one component (proposed, [ADR 0023](docs/adr/0023-space-panel-on-the-right-beside-the-pane-editor.md)).
- Edit files with CodeMirror 6, not Monaco: explicit save, no overwrite of a changed file without a choice, writes only inside space directories; supersedes the editing exclusion of #952 (accepted, [ADR 0024](docs/adr/0024-edit-files-in-poimen-with-codemirror-6.md)).
- A worktree start needs no confirmation once allowed: asked once, a limit, a notification, a setting; supersedes ADR 0012 and 0025 in part (accepted, [ADR 0026](docs/adr/0026-worktree-starts-need-no-confirmation.md)).
- Remove the worktrees of finished workers: only those `start_agent` created, never forced, a setting turns it off (proposed, [ADR 0027](docs/adr/0027-remove-the-worktrees-of-finished-workers.md)).
- User-defined status of a space and a board of lanes: a server-owned field, a drop writes only status and rank, no automatic GitHub moves (proposed, [ADR 0028](docs/adr/0028-user-defined-status-of-a-space-and-a-space-board.md)).
- Multi-repo task spaces: task folder `<tasksDir>/<task>/<repo>` as cwd, one worktree per repo on one branch, `repoGroups[]` (accepted, [ADR 0029](docs/adr/0029-multi-repo-task-spaces-and-repository-groups.md)).
- Azure DevOps via the `az` CLI, source roots, `origin` wins over a root, clone into the root; extends ADR 0005 (accepted, [ADR 0030](docs/adr/0030-azure-devops-access-and-source-roots.md)).
- Accounts per agent provider: a config directory per account, no token (proposed, [ADR 0031](docs/adr/0031-accounts-per-agent-provider.md)).

## Verification

```sh
pnpm check && pnpm lint && pnpm format:check && pnpm test && pnpm build
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
pnpm ratchets
```

Before a push: `pnpm check:changed [base]` runs only what the changed paths need (`scripts/changed-paths.json`, as in CI).
The full run above stays before the pull request.

`pnpm ratchets` (`scripts/ratchets/`) runs checks with a baseline that may only shrink: files over 800 lines, real-time waits and unnumbered skips in tests, paths named in the notes that do not exist, and the size of this file.
When one fails, fix the cause (split the file, wait on a condition, correct the path, move text to `docs/agents/`); never add to a baseline by hand.
When you fixed entries, `pnpm ratchets --prune` lowers the baselines (it never adds or raises one).
Run it alone and first (it takes seconds, no build): after a change near a limit, before build and tests; a fix only a ratchet asked for needs `pnpm ratchets` and the touched tests, not the full suite again.

## CI and releases

- Reusable workflows and actions of GravionLabs/ci are pinned to a commit SHA with the version as a comment (`@<sha> # v1.15.0`), never `@main` or a branch; Renovate updates them.
  Details: `docs/agents/ci-and-releases.md`.
- Manual acceptance: [`docs/manual-acceptance.md`](docs/manual-acceptance.md) is the checklist per OS and package (macOS `.dmg`; Windows `-setup.exe` and `.msi`; Linux `.deb`, `.rpm` and `.AppImage`) that CI cannot run.
  The RC test is done by hand beside the release PR, not as a gate before it (owner decision 2026-11-07), with `tauri dev` and the installers of the pre-release; no `release-test` issue is created per milestone anymore.
  A gap does not block the release PR; it becomes a bug.
- Work is integrated on `release/next`: every PBI branch is cut from it and its PR targets it (squash); `main` only receives the release PR (merge commit).
  `release.yml` versions with GitVersion, writes `CHANGELOG.md` with git-cliff and tags `v<version>`.
  README "Releases" has the rules.
- Release flow: release review -> pre-release (`release.yml` dispatched on `release/next`, the channel comes from the branch: `v<version>-rc<nnn>`, GitHub pre-release, installers without MSI and RPM, no commit, no changelog, no issue closing) built as **Poimen RC** (`POIMEN_CHANNEL=rc` and the overlay `src-tauri/tauri.rc.conf.json`: identifier `dev.gravionlabs.poimen.rc`, `mainBinaryName` `poimen-rc`, sidecar `poimen-server-rc` from `scripts/prepare-sidecar.sh`, no updater artifacts or endpoint), installed next to the stable app; `RC` in the window title (`lib.rs::window_title`, `core/backend.ts::windowTitle`) and the status bar (`app_channel`) -> release PR open at once -> manual RC test beside it (`docs/manual-acceptance.md`) -> bugs in the milestone while the release PR is open become a new RC, otherwise they go to the next milestone -> human merge of the release PR.
  GitVersion (`tag-prefix`) and git-cliff (`tag_pattern`) ignore `-rc` tags; `releases/latest` ignores pre-releases (`docs/updater.md`).
  A dispatch on any other branch builds `-beta<nnn>` installers as workflow artifacts (no tag, release or commit).
