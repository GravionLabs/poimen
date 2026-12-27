# Dependencies and security

Read before you touch Renovate, action pins, cargo-deny or a security feature.

## cargo-deny

- A new license in the dependency graph is a decision: add it to `src-tauri/deny.toml` with the reason in the pull request.
- An exception needs a `reason` with `expires YYYY-MM-DD` (the `deny-exceptions` ratchet).

## Renovate

- Renovate runs with a GravionLabs CI app token, so its pull requests start CI.
- The repository sets no `groupName` of its own (a later rule would split the group of the preset) and no `baseBranchPatterns`: updates target `release/next` and reach `main` with the release, without a back-merge (owner decision 2026-12-05).
- `GravionLabs/ci` (workflows and actions) is referenced at the major tag `@v1`, never `@main` or a branch, with `pinDigests: false` (owner decision 2026-11-29).
- Third-party actions are pinned to a commit SHA with the version as a comment (`@<sha> # v1.15.0`).
- Between a release merge and the recreated `release/next` Renovate finds no base branch and skips that run.
- No automerge: a person reviews and squash-merges.
- `.agents/` is not scanned, as it holds skills and templates for other repositories.

## Security features

- CodeQL (`codeql.yml`) is not a required check.
  A pull request analyzes Rust only when it changes a Rust path, or when its files cannot be read; the pattern lives in `codeql.yml`, not in `scripts/changed-paths.json`, whose `rust` rule also matches frontend and `ci.yml` paths (#2367).
- Dependabot alerts (without security updates, Renovate opens the pull requests), secret scanning with push protection and private vulnerability reporting are repository settings, not files.
