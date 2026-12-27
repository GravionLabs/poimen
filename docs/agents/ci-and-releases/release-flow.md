# Release flow

Read before you touch the release steps, pre-releases, the Homebrew cask, the AUR package or the changelog.

## Steps

1. Release review, then the release PR is opened at once.
2. Manual test beside it with `pnpm tauri dev` on `release/next` (`docs/manual-acceptance.md`); package items run on the published release.
   No pre-release is built for it (owner decision 2026-12-07).
   The test is no gate (owner decision 2026-11-07): a gap does not block the release PR, it becomes a bug.
3. Bugs found while the release PR is open are fixed on `release/next`, otherwise they go to the next milestone.
4. A human merges the release PR.

## After a release

- `release-next-version` merges the tag into `release/next` (`scripts/release-carry.mjs`): GitVersion only counts from tags in the history of a branch, and the stable tags sit on commits of `main`.
- After a conflict the job fails and has carried only the version files and the protocol table.
  Merge by hand: branch from `release/next`, `git fetch --tags origin && git merge --no-ff v<version>`, PR into `release/next`, merged with a **merge commit** (a squash loses the tag again).
  Until then rc and beta versions count from the older release; a dispatch whose version is not above the latest one is refused.
- A branch cut before the merge keeps the old base: update it from `release/next` before a beta.

## Pre-releases

- A dispatch of `release.yml` on `release/next` builds an rc: GitHub pre-release, no commit, changelog or issue closing, no MSI or RPM.
  It installs next to the stable app as **Poimen RC** with its own identifier and names and no updater.
- GitVersion and git-cliff ignore `-rc` tags, and `releases/latest` ignores pre-releases (`docs/updater.md`).
- A dispatch on any other branch builds beta installers as workflow artifacts only.

## Homebrew cask

- The cask lives in the tap `GravionLabs/homebrew-tap`; the GravionLabs CI app must be installed there.
- Only a stable release pushes it; a beta dispatch is the dry run (diff, no push) and an rc gets none.

## AUR package

- `poimen-bin` repackages the `.deb`; only a stable version gets one, because `pkgver` cannot hold a `-`.
- `.SRCINFO` is written by the script, not by `makepkg --printsrcinfo` (no `makepkg` on the runner); its output was byte-identical to `makepkg --printsrcinfo` in an Arch container (0.60.0), so keep the field order when you add a field.

## Changelog

- `cliff.toml` keeps `split_commits = false`: a squash merge keeps the branch commits in its body, and reading them listed one change several times.
- Merge commits of the release PR are not conventional and stay filtered.
