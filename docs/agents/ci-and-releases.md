# CI, Renovate, security and signing

The CI workflow, Renovate, security features and macOS signing.
Read before you touch these areas.
Notes on a change go here, not in `AGENTS.md`.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0013](../adr/0013-install-poimen-server-on-a-machine-from-the-app.md): install `poimen-server` on a machine from the app, confirmed and checksum verified.
- [ADR 0019](../adr/0019-agent-scripts-format-and-runner.md): agent scripts: Markdown with frontmatter, listed tools only, trust per file.

## Notes

- `.github/workflows/ci.yml`: the `changes` job outputs `frontend` (`src/`, Node/Angular config), `rust` (`src-tauri/`, `rust-toolchain.toml`) and `app` (either, because the app crate embeds the built frontend); a change of `ci.yml` sets all.
  Jobs of an untouched area are skipped: `frontend` (check, lint, format, test, build), `rust-server` (fmt of the workspace, clippy and test of `poimen-protocol`, `poimen-client`, `poimen-server`, `poimen-core`, `poimen-console`, `poimen-pty-host`; no Tauri libraries, no frontend build), and on `app` the `rust` job (app crate `poimen-app`: clippy and test with the Tauri Linux libraries and the built frontend) and `windows` (tests of the server crates, clippy of the app crate), all through GravionLabs/ci `@v1`.
  Its always-running `ci` gate job (needs every job; green when the checks passed or were skipped) and `pr-checks / PR checks` (`pr-checks.yml`: readiness, Conventional Commit title) are the checks required on `main` and `release/**`.
  The release pull request (`release/next` -> `main`) skips the area jobs (#1835): its `ci` job waits for the run of the same commit on `release/next` (push or manual run) and takes over the result; red, cancelled or missing is red (rerun that run or start CI there by hand, then rerun the `ci` job).
  Pull requests restore the cargo caches and save none (`cache-save`), or their copies push those of `release/next` out of the 10 GB of the repository.
- cargo-deny (#1021): the `cargo-deny` job of `ci.yml` (area `rust`, needed by the `ci` gate) runs `cargo deny --locked check` through `EmbarkStudios/cargo-deny-action` (pinned to a SHA) with `src-tauri/deny.toml`: advisories (yanked crates denied), licenses (an allow list of the licenses in the graph; a new license is a decision, add it with the reason in the pull request), sources (crates.io only).
  An exception (advisory `ignore`, `[[licenses.exceptions]]`) needs a `reason` containing `expires YYYY-MM-DD`; the fixed ratchet `deny-exceptions` fails without both and after the date.
  Locally: `cd src-tauri && cargo deny --locked check`.
- Renovate (#729): `.github/renovate.json5`, run by `.github/workflows/renovate.yml` (weekly, Monday 03:00-04:00 UTC, and `workflow_dispatch` with a dry run) with a token of the GravionLabs CI app (`CI_APP_ID`, `CI_APP_PRIVATE_KEY`), so its pull requests start CI; `renovate-config.yml` validates the file on pull requests.
  It updates `npm` (root and `site/`), `cargo` (`src-tauri`, `vendor/` ignored) and `github-actions` before 6am on Monday (`Europe/Zurich`).
  The preset `github>GravionLabs/ci:release-next` sets the base branch `release/next` and one group, `all non-major dependencies` (every minor, patch, pin and digest update); majors get one pull request each (label `major`).
  The repository sets no `groupName` of its own (a later rule would split the group again) and no `baseBranchPatterns`, so a dependency update reaches `main` with the release without a back-merge (owner decision 2026-12-05, GravionLabs/ci#325, #1680; it replaces the default branch of #911).
  Exactly pinned packages stay pinned; the preset `github>GravionLabs/ci` holds a release back for 7 days (security fixes, `GravionLabs/ci` itself and `@gravionlabs/helix-*` exempt) and pins actions to commit SHAs.
  The repository's `packageRules` entry for `GravionLabs/ci` sets `pinDigests: false`: the workflows reference `@v1` (owner decision 2026-11-29, GravionLabs/ci#287, which replaces the SHA pin of GravionLabs/ci#239), so no digest pin of `GravionLabs/ci` is proposed; third-party actions stay pinned to commit SHAs.
  Vulnerability alerts (label `security`) join the grouped pull request at once.
  Between a release merge and the recreated `release/next` Renovate finds no base branch and skips that run.
  `.agents/` (skills and templates for other repositories) is not scanned; the readiness check needs no `Closes #n` (GravionLabs/ci#273, since v1.19.0); the dashboard is the issue `[PBI] chore: Dependency Dashboard`.
  No automerge: a person reviews and squash-merges like any work PR; a change of only a lockfile still runs its area's CI job (`pnpm-lock.yaml` frontend, `src-tauri/Cargo.lock` rust, `site/` the Pages dry run).
  No automerge: a person reviews and squash-merges like any work PR; a change of only a lockfile still runs its area's CI job (`pnpm-lock.yaml` frontend, `src-tauri/Cargo.lock` rust, `site/` the Pages dry run).
- Security features (#729): CodeQL (`codeql.yml`, advanced setup: `javascript-typescript`, `rust`, `actions`, on pushes and pull requests to `release/next` and `main` and weekly; not a required check, `ci` stays the only one), Dependabot alerts (alerts only, security updates off, Renovate opens the pull requests), secret scanning with push protection and private vulnerability reporting (`SECURITY.md`); these are repository settings, not files.
- Sidecars (#605, #1316, #1660): `scripts/prepare-sidecar.mts [target]` (`pnpm sidecar`; TypeScript run by Node, so no bash on Windows; `scripts/prepare-sidecar.sh` is a wrapper that `release.yml` calls) builds `poimen-server`, `poimen-pty-host`, the CLI `poimen` and `agent-scripts` and copies them target-suffixed into `binaries/` of the app crate (`-rc` names, and `poimen-cli-rc` for the CLI, with `POIMEN_CHANNEL=rc`), the `bundle.externalBin` of `tauri.bundle.conf.json` and `tauri.rc.conf.json`; the `installers` job of `release.yml` runs it.
  `agent-scripts` is the binary of the git dependency of `src-tauri/Cargo.toml` (ADR 0019 "In the apps"): `cargo build -p agent-scripts --bin agent-scripts --locked` builds the tag of `Cargo.lock`, so a Renovate bump of the tag updates library and binary together.
  The `server-linux` job packs `poimen-server`, `poimen-pty-host`, `agent-scripts` and the console `poimen` (all four with `-rc` names on rc) into `poimen-server-<version>-<target>.tar.gz`, which the install from the app (ADR 0013, `server_install.rs`) checks with `--version` and moves into `~/.local/bin`.
  The app finds the runner beside its executable, then on the login-shell `PATH` (`agent_scripts_bin.rs`, command `agent_scripts_program`); for `pnpm tauri dev` run `scripts/prepare-sidecar.sh --dev` once, which builds it into `target/debug/` of the app crate, beside the dev app.
  macOS signing needs no list: Tauri signs every externalBin.
- Portable build (#1660): `pnpm portable [-- --target <triple>]` (`scripts/portable.mts`) builds the four sidecar binaries and `tauri build --no-bundle` and copies them into `dist/portable/poimen-portable-<version>-<target>/` (`poimen-rc-portable-…` with `POIMEN_CHANNEL=rc`): `poimen-app[.exe]` next to `poimen-server`, `poimen-pty-host`, `poimen` and `agent-scripts` under their plain (or `-rc`) names, the layout the app and the server look up beside their executable.
  Local use only: no updater, no PATH entry, no hooks install, on macOS no `.app` bundle.
  Tests: `scripts/prepare-sidecar.test.mts`, `scripts/portable.test.mts` (in the `ratchets` job of `ci.yml`).
- macOS signing (#45): `release.yml` signs and notarizes the arm64 app and its sidecars from the `APPLE_*` secrets (`scripts/macos-signing.sh plan|verify`, tested by `macos-signing.test.sh`; docs/releasing.md).
  `macos-signing.sh sign-binaries <dir>` (#1015) signs and notarizes bare binaries with the same secrets, for the macOS server archive (#1839).
  A stable release without them fails, rc/beta/fork builds are unsigned with a warning.
- Path rules (#1022): `scripts/changed-paths.json` (`frontend`, `rust`, `rustAll` regexes) is read by the `changes` job (`node scripts/check-changed.mjs --github-output <base sha>`) and by `pnpm check:changed [base]` (default `origin/release/next`; changes since the merge base, uncommitted and untracked files included).
  It runs ratchets, `pnpm check`, `lint`, `format:check` and the related specs when `frontend` matches, and `cargo fmt --check`, clippy and test of the changed crates plus their dependents (path dependencies in `Cargo.toml`; `rustAll` paths select every crate).
  Related specs (#1922): `vitest related` over the changed frontend files; a changed `.html` or `.css` stands for the `.ts` files beside it that load it.
  The `testsAll` paths (`package.json`, the lockfile, `tsconfig*.json`, `vitest.*`) run the full suite.
  `--all` runs every area whatever changed, with the full suite and `pnpm build`.
  Only CI finds these failures (the build and the full suite run there):
  a failure of `ng build` that `ngc --noEmit` misses (bundling, budgets);
  a spec that reads a file instead of importing it (`readFileSync` of a template, stylesheet, JSON or `package.json`: the contrast, lint and usage specs), when only that file changed;
  a spec that reached a deleted or renamed file in a way `ngc` and `tsc` do not check.
  A pass prints one line (the steps that ran and the skipped ones).
  A failure prints the captured output of the failed step only, under a header with its exit code.
  `--verbose` streams every step as it runs.
  `--dry-run` prints the plan only.
  Tests: `scripts/check-changed.test.mjs` (in the `ratchets` job).
- Ratchets (#947): the `ratchets` job of `ci.yml` (always runs, no dependencies) runs `node --test scripts/ratchets/checks.test.mjs` and `node scripts/ratchets/run-ratchets.mts`; the `ci` gate needs it.
  It checks out the full history (`fetch-depth: 0`): the runner compares each baseline with the one at the merge base with the base branch (#1917).
  `GravionLabs/ci` is referenced at `@v1` (owner decision 2026-11-29, GravionLabs/ci#287); third-party actions are pinned to a commit SHA with the version as a comment (`AGENTS.md` has the rule).
- Issue forms (#1023, #1145): `.github/ISSUE_TEMPLATE/bug_report.yml` is for users (version, OS and package, steps, `poimen doctor`); `bug_internal.yml` is for bugs the team finds itself and renders the body of a PBI (Overview, Repro, Acceptance Criteria, Technical Notes, then the `Tier:` and `Size:` lines and `## Definition of Done` that `planner refine` reads).
  A form cannot set a milestone: `github-milestone assign` after creating the issue.
- Changelog (#1377): `cliff.toml` sets `split_commits = false`, so only the subject of a commit counts, one entry per pull request.
  A squash merge on `release/next` keeps the commits of its branch as `* type: message` lines in the body; reading them listed one change several times.
  Merge commits of the release PR are not conventional and stay filtered.

## Release flow

- Release flow: release review -> release PR open at once -> manual test beside it with `pnpm tauri dev` on `release/next` (`docs/manual-acceptance.md`; no pre-release is built for it, owner decision 2026-12-07; package items run on the published release) -> bugs in the milestone while the release PR is open are fixed on `release/next`, otherwise they go to the next milestone -> human merge of the release PR.
  A pre-release can still be built (`release.yml` dispatched on `release/next`: `v<version>-rc<nnn>`, GitHub pre-release, installers without MSI and RPM, no commit, no changelog, no issue closing) as **Poimen RC** (`POIMEN_CHANNEL=rc` and the overlay `src-tauri/tauri.rc.conf.json`: identifier `dev.gravionlabs.poimen.rc`, `mainBinaryName` `poimen-rc`, sidecar `poimen-server-rc` from `scripts/prepare-sidecar.sh`, no updater artifacts or endpoint), installed next to the stable app; `RC` in the window title (`lib.rs::window_title`, `core/backend.ts::windowTitle`) and the status bar (`app_channel`).
  GitVersion (`tag-prefix`) and git-cliff (`tag_pattern`) ignore `-rc` tags; `releases/latest` ignores pre-releases (`docs/updater.md`).
  A dispatch on any other branch builds `-beta<nnn>` installers as workflow artifacts (no tag, release or commit).
- Homebrew cask (#1025): `brew install --cask gravionlabs/tap/poimen` from the tap `GravionLabs/homebrew-tap` (`Casks/poimen.rb`, `brew audit`/`brew style` in its own CI).
  The `homebrew` job of `release.yml` runs after `publish` of a stable release: it reads the `.dmg` line of the release's `SHA256SUMS`, renders the cask with `scripts/homebrew-cask.sh` (tested by `homebrew-cask.test.sh`; numeric versions only) and pushes it to the tap's `main` with a token of the GravionLabs CI app limited to the tap (the app must be installed there).
  A beta dispatch is the dry run (its own `.dmg` artifact, the diff, no push); an rc gets no cask.
  The cask has `auto_updates true` (Tauri updater) and links the console (`binary`).
