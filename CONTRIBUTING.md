# Contributing to poimen

How to build poimen, how the code is laid out, how releases are made and how the site is published.
The user guide is on the site: <https://gravionlabs.github.io/poimen/guide/>.
Rules for coding agents (and humans) working in this repository are in [AGENTS.md](AGENTS.md); the area notes are in `docs/agents/`.

## Development

Needs Rust 1.100.1 (the toolchain is pinned in `rust-toolchain.toml`), Node.js 26 (pinned in `.nvmrc`) and pnpm.

```sh
pnpm install
pnpm tauri dev
```

Every task worktree builds `src-tauri` cold, so a machine-wide sccache shares the Rust build across worktrees.
It is set with `rustc-wrapper` in `~/.cargo/config.toml`, never in the repository.
The [machine setup guide](https://gravionlabs.github.io/skills/guides/machine-setup) has the steps.

There is no Intel build of the macOS app; on an Intel Mac, build poimen from source as above.

### Portable build

A complete app without an installer (app, `poimen-server`, `poimen-pty-host`, `poimen` and `agent-scripts` in one directory) for the host, or a given target, on Linux, macOS and Windows:

```sh
pnpm portable                     # dist/portable/poimen-portable-<version>-<target>/
pnpm portable -- --target x86_64-pc-windows-msvc
```

Start `poimen-app` (`poimen-app.exe`) from that directory; it starts the `poimen-server` next to it.
It does not update itself, adds nothing to the PATH and is no `.app` bundle on macOS.
Needs the Rust toolchain (`rustup`, the version comes from `rust-toolchain.toml`) and, on Windows, the Visual Studio Build Tools with "Desktop development with C++".

### Checks

| Check | Command |
|---|---|
| Frontend types (incl. templates) | `pnpm check` |
| Frontend lint (oxlint for TypeScript, ESLint for templates) | `pnpm lint` |
| Frontend format (oxfmt) | `pnpm format:check` |
| Frontend tests | `pnpm test` |
| Frontend build | `pnpm build` |
| Rust tests | `cd src-tauri && node ../scripts/gate.mjs test-dirs cargo nextest run && cargo test --doc` (`cargo install cargo-nextest --locked`) |
| Rust format and lint | `cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings` |

What a session runs, the ratchets and the gate are in [AGENTS.md](AGENTS.md), "Verification".

CI (`.github/workflows/ci.yml`, built on GravionLabs/ci) runs the frontend checks and `cargo fmt`, `clippy` and the tests of `src-tauri` on every pull request, on `windows-latest` the tests of the server crates and `clippy` of the app crate, and on `macos-latest` (Apple silicon) `clippy` and the tests of the server crates; its gate job `ci` and the `pr-checks / PR checks` job are the required checks.

### Editors

- **VS Code** (`.vscode/`, install the recommended extensions): the launch configuration "Tauri Dev" runs `pnpm tauri dev`; "Debug Rust" starts the background task `ui:dev` (`ng serve` on port 1420), waits until it is ready and debugs `src-tauri/target/debug/poimen-app` under CodeLLDB; "Debug Rust tests" debugs the `src-tauri` unit tests.
  The tasks `check`, `test` and `cargo test` run the checks.
- **Zed** (`.zed/`): `task: spawn` offers `pnpm tauri dev`, `ng serve`, `pnpm test` and `cargo test`; `debugger: start` offers "Debug Rust" under CodeLLDB.
  Start the `ng serve` task first, Zed has no background pre-launch task.
- **Frontend**: a debug build loads the UI from `http://localhost:1420`; debug it in the webview DevTools (right click > Inspect, or `Cmd+Option+I` / `Ctrl+Shift+I`).

### App icon

The icon source is `src-tauri/icons/source/icon.svg` (1024 x 1024, a dark π, the first letter of ποιμήν, on a gold squircle).
After changing it, regenerate all sizes and drop the mobile outputs:

```sh
pnpm tauri icon src-tauri/icons/source/icon.svg
rm -rf src-tauri/icons/android src-tauri/icons/ios
```

## Architecture

```
┌──────────────── poimen (Tauri) ────────────────┐
│ sidebar: spaces / terminals / agent status     │ ◄── events.subscribe (server.sock)
│ tabs: one xterm.js for the active tab          │ ──► requests, terminal.attach
└───────────────┬────────────────────────────────┘
                │ one socket under the runtime dir
                ▼
          poimen-server  (owns the PTYs, one per user, started by poimen,
                          outlives the app; agent status from Claude Code
                          and Copilot hooks)
```

- **`poimen-server` is the only backend** ([ADR 0042](docs/adr/0042-own-backend-one-poimen-binary-and-built-in-github-views-and-harnesses.md)).
  The release bundles it next to the app (`externalBin`).
  The protocol is in [docs/protocol.md](docs/protocol.md).
- **Auto start.**
  The start sits behind a `Backend` trait (`ensure_running`, `src-tauri/src/backend.rs`).
- **Angular frontend.**
  The UI is Angular 22 with helix-ui (light and dark follow the system); `src/app/core` is the bridge to the Tauri commands and events, `src-tauri` stays a thin shell ([ADR 0001](docs/adr/0001-frontend-stack.md)).
- **Events are invalidation signals.**
  Every server event triggers a debounced re-read of the space, tab and terminal lists.
  `agent.status_changed` is applied right away.
- **Where the views live.**
  The GitHub tab: pull requests in `src-tauri/src/github_pulls.rs` (ADR 0042), issues in `src-tauri/src/github_issues.rs` and `src/app/github/issues*.ts`, milestones in `src-tauri/src/github_milestones.rs` and `src/app/github/milestones*.ts`, all under `src/app/github/`.
  The Runs tab: `src-tauri/src/deliver.rs` and `src/app/deliver/`.
  The layout resolver is `poimen_core::layout::resolve` and `space_layout::inputs`.
  The bundled color schemes with their values and licenses are in `src/app/themes/`.
  The Flow tab draws its graph with `@gravionlabs/helix-flow` (`@foblex/flow` is its peer dependency), loaded on first use of the tab; it is unit tested but still needs a manual check in the running app.
- **The orchestration skill.**
  This repository is the source of truth for the text of the skill `poimen mcp` serves (`src-tauri/crates/poimen-console/skills/`, [ADR 0021](docs/adr/0021-mcp-2026-07-28-and-its-extensions.md)).

## Names

| Part   | macOS                                  | Windows             | Linux                     |
| ------ | -------------------------------------- | ------------------- | ------------------------- |
| App    | `poimen.app/Contents/MacOS/poimen-app` | `poimen-app.exe`    | `/usr/bin/poimen-app`     |
| CLI    | `poimen` ([ADR 0042](docs/adr/0042-own-backend-one-poimen-binary-and-built-in-github-views-and-harnesses.md)) | `poimen.exe` | `/usr/bin/poimen` |
| Server | `poimen-server`                        | `poimen-server.exe` | `/usr/bin/poimen-server`  |

The Cargo package of the app is `poimen-app` (library `poimen_lib`).
The product name, the identifier `dev.gravionlabs.poimen` and with them the config directory stay `poimen`.
The RC overlay builds `poimen-rc` and `poimen-server-rc`.

## Bug labels

The labels `regression` and `critical` feed the 1.0 gate; [ADR 0043](docs/adr/0043-poimen-1-0-scope-and-release-gate-from-own-use.md) says which bugs count.

- `regression`: the bug breaks something that an earlier release shipped.
- `critical`: the bug blocks daily work or loses data.

The maintainer who triages a bug, or an agent they ask to, sets both when the bug is first looked at, before work on it starts, and corrects them when the analysis of the cause changes an answer.
Both bug forms ask the two questions; the answers set no label by themselves, and the reporter sets none.
For a bug filed without a form, triage answers the questions itself.

## Releases

- Work branches are cut from `release/next` and merge into it; the `Release branch` workflow keeps the release PR `release/next` → `main` open and current (`github-release` skill).
- Work PRs into `release/**` are **squash** merged; their PR title must be a Conventional Commit (`pr-checks` title job) and becomes the one commit of the change.
  The `release` ruleset also allows `merge`, but only for a merge of a release tag or of `main` into `release/next` (a squash drops the ancestry); never merge a work PR that way.
- A release is made by merging that release PR into `main` with a **merge commit, never squash** (the `main` ruleset allows only merge commits), so GitVersion sees every commit.
  A hotfix PR into `main` is merged the same way, and every commit of it must be a Conventional Commit.
- **How a release reaches `release/next`.** After the push to `main`, the job `release-next-version` of `release.yml` (`scripts/release-carry.mjs`) merges the tag `v<version>` into `release/next` with a merge commit and, in the same push, writes the version files and the protocol table.
  The tag is then in the history of `release/next`, so rc and beta versions count from it, and `CHANGELOG.md` there has the published entries.
  **After a conflict** the job pushes no merge: it carries the version files and the protocol table, fails and names the files.
  Cut a branch from `release/next`, run `git fetch --tags origin && git merge --no-ff v<version>`, resolve, open a PR into `release/next` and merge it with a **merge commit, never squash**.
- The `ci` check of the release PR takes over the run of its head commit on `release/next` and, on the merge ref, runs the jobs of every area that `main` adds to the merge (so a lock file the merge leaves stale fails before the merge).
  It does not run again when `main` moves afterwards: close and reopen the release PR to check the new merge ref.
- The version comes from Conventional Commits (`versioning/determine-version` of GravionLabs/ci, `GitVersion.yml`): `fix:`/`perf:`/`revert:` → patch, `feat:` → minor, `type!:` or `BREAKING CHANGE:` → major.
  A release with only fixes is a patch, one with a `feat:` a minor.
- While the version is 0.x, use **no** `!` and no `BREAKING CHANGE:` until 1.0 is intended: either one jumps the version to 1.0.0.
- On the push to `main`, `.github/workflows/release.yml` runs the CI checks, determines the version, creates a draft release without a tag, builds all files into it and checksums them. Only then it commits the version and `CHANGELOG.md` (git-cliff, `cliff.toml`) to `main` in one commit, pushes it together with the tag `v<version>`, publishes the draft and closes the delivered issues and shipped milestones ([docs/releasing.md](docs/releasing.md), "Order of a release").
  The release commit is pushed with a token of the GitHub App GravionLabs CI (bypass actor of the `main` ruleset).
  A push that changes no file since the latest stable tag, as an empty release PR, releases nothing ([docs/releasing.md](docs/releasing.md), "A push without a change").
- `release.yml` writes the released version into `package.json`, `src-tauri/Cargo.toml`, `Cargo.lock` and `src-tauri/tauri.conf.json` in every build job (`scripts/release-stamp.mjs`) and commits the same files, with the protocol table and `CHANGELOG.md`, on top of the built commit (`docs: update CHANGELOG.md for v<v> [skip ci]`), so the tag points at manifests carrying the released version.
  Between releases they hold the previous release's version.
- The status bar shows `frontend poimen <version>` (the Tauri app version from `tauri.conf.json`) and `backend poimen <version>` (poimen-server; `backend poimen ?` when unreachable or too old; warning colour and tooltip when the protocol differs from the supported one).
  The `tauri.conf.json` version, set by `release.yml`, is the source of truth.
  The app and the `poimen-*` crates inherit one workspace version, so both labels agree after a release (`src-tauri/tests/versions.rs` guards it).
  Local builds show the last released version.
- The same run builds the installers before the tag exists and attaches them to the draft release `v<version>`: Linux x64 (`.deb`, `.rpm`, `.AppImage`), macOS arm64 (`.dmg`; no Intel build) and Windows x64 (`.msi`, `.exe`).
  Their names and the status bar carry the released version.
  The macOS app is signed and notarized when the Apple secrets exist ([#45](https://github.com/GravionLabs/poimen/issues/45), [docs/releasing.md](docs/releasing.md)); Windows installers are **not code-signed** yet and SmartScreen warns on first start.
  The `checksums` job then attaches `SHA256SUMS` over the installers and update archives and attests them with `actions/attest-build-provenance` (`scripts/release-checksums.sh`, #522); users verify a download with `gh attestation verify <file> --repo GravionLabs/poimen` (installation guide, "Verify the download").
  They come from the `GravionLabs/ci/tauri/installers@v1` action (the building block of `tauri-app.yml`; the workflow itself assumes a root Cargo workspace and does its own versioning and release).
  A manual `workflow_dispatch` run of `release.yml` on a branch builds the same matrix as a `-beta<nnn>` version (see below) and uploads it as workflow artifacts, with no tag, release or commit; pull requests never build installers.
- **Pre-release (RC).**
  Run `release.yml` with `workflow_dispatch` on `release/next`; the channel comes from the branch (`determine-version` of GravionLabs/ci, no input).
  It gives `<next stable>-rc<nnn>` (`nnn` = commits since the last stable tag, zero-padded to three digits, so each commit has its own number), the run builds into a draft, then tags `v<version>` on the built commit of `release/next` and publishes the draft as a GitHub **pre-release** with the installers: Linux `.deb`, `.AppImage`, macOS `.dmg`, Windows `-setup.exe`; no `.msi` (WiX needs a numeric version) and no `.rpm` (an RPM version allows no `-`).
  It commits nothing to `main` or `release/next`, does not touch `CHANGELOG.md` and closes no issues.
  GitVersion (`tag-prefix` in `GitVersion.yml`) and git-cliff (`tag_pattern` in `cliff.toml`) ignore `-rc` tags, so the next stable version and its changelog are the same with and without pre-releases.
  A dispatch whose version is not above the latest stable tag stops before the draft is created: the branch lacks that release in its history (update it from `release/next`).
  On any other branch the same dispatch gives `<next stable>-beta<nnn>` and uploads the Linux `.deb` and `.AppImage`, macOS `.dmg` and Windows `-setup.exe` as workflow artifacts (7 days); no tag, release or commit.
  Both are built for the channel `rc` (`POIMEN_CHANNEL=rc`, overlay `src-tauri/tauri.rc.conf.json`) and install as **Poimen RC** next to the stable app, with their own server (`poimen-server-rc`), settings (`~/.config/poimen-rc/`) and hooks; they never update themselves, and stable installs never get a pre-release as an update, see [docs/updater.md](docs/updater.md).
  A pre-release installs the CLI as `poimen-cli-rc` beside the "Poimen RC" app.
- **Release flow:** release review of `release/next` -> release PR open at once -> manual test beside it with `pnpm tauri dev` on `release/next` ([`docs/manual-acceptance.md`](docs/manual-acceptance.md), #432; no pre-release is built for it, the test is no gate) -> bugs in the milestone while the release PR is open are fixed on `release/next`, otherwise they go to the next milestone -> human merge of the release PR (the stable release).
- The installers also carry signed update packages and `latest.json` (secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, `src-tauri/tauri.bundle.conf.json`); the status bar offers **Check for updates**, see [docs/updater.md](docs/updater.md).
- **Test directories.** `pnpm gate test-dirs <command>` fails when a test run leaves directories behind ([docs/agents/tests/environment.md](docs/agents/tests/environment.md)).
- **1.0 gate.** `pnpm gate --since <date>` prints the state of the release gate of [ADR 0043](docs/adr/0043-poimen-1-0-scope-and-release-gate-from-own-use.md), one line per item: `pass`, `fail` or `unknown`.
  `<date>` is the start of the stability window to check.
  It only reads (issues and CI runs with `gh`, the logs of poimen on this machine), so run it on the machine of the own use; `--help` states the number of read calls.
- Tags are `v<major>.<minor>.<patch>`, as in the other GravionLabs repositories; milestones are named `M<n>` while open and get the version when the release is tagged (`M<n> (x.y.z)`); the milestones up to `v0.7.1` were renumbered in release order (`M1 (0.2.0)` to `M7 (0.7.1)`).
- The public site (`site/`, Astro Starlight, published to GitHub Pages by `.github/workflows/pages.yml`) is described in "Site" below.
- The rulesets `main` and `release` are created by `scripts/setup-rulesets.sh`.

## Site

<https://gravionlabs.github.io/poimen/>: landing page, download links of the latest release (resolved from the GitHub API when the page opens, falling back to the release page), the user guide and feature overview; the decision records of `docs/adr/` stay in the repository and are not published.
It lives in `site/` (Astro Starlight with `@gravionlabs/helix-starlight`; a member of the pnpm workspace, and excluded from the app's lint and format checks).

```sh
pnpm install && cd site && pnpm dev    # local preview; `pnpm build` (dead links fail it), `pnpm test`
```

`.github/workflows/pages.yml` builds it on pull requests that touch `site/` (dry run) and deploys on a push to `main` through the `GravionLabs/ci` Pages workflow, whose input `deploy` (default `true`) is the switch (Settings > Pages > Source: GitHub Actions).
The screenshots in `site/public/screenshots/` are real captures with demo data; `pnpm screenshots` makes them (see `docs/agents/release-and-site.md`).
The videos in `site/public/videos/` are rendered, never committed: `pnpm videos:console` records the console from `site/tapes/console.tape` (needs vhs, ttyd, ffmpeg and the release binaries on `PATH`; `scripts/videos/ci-setup.sh` installs them).
