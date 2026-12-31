# Dependencies and security

## cargo-deny

- A new license in the dependency graph is a decision: add it to `src-tauri/deny.toml` with the reason in the pull request.

## Renovate

- Renovate runs with a GravionLabs CI app token, so its pull requests start CI.
- Updates target `release/next` and reach `main` with the release, without a back-merge (owner decision 2026-12-05).
- `GravionLabs/ci` (workflows and actions) is referenced at the major tag `@v1`, never `@main` or a branch, with `pinDigests: false` (owner decision 2026-11-29).
- Third-party actions are pinned to a commit SHA with the version as a comment (`@<sha> # v1.15.0`).
- Between a release merge and the recreated `release/next` Renovate finds no base branch and skips that run.
- No automerge: a person reviews and squash-merges.

## Security features

- CodeQL (`codeql.yml`) is not a required check.
- Dependabot alerts (without security updates, Renovate opens the pull requests), secret scanning with push protection and private vulnerability reporting are repository settings, not files.
