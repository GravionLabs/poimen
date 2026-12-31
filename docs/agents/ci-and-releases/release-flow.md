# Release flow

## After a release

- `release-next-version` merges the tag into `release/next` (`scripts/release-carry.mjs`): GitVersion only counts from tags in the history of a branch, and the stable tags sit on commits of `main`.
- After a conflict the job fails and has carried only the version files and the protocol table.
  Merge by hand: branch from `release/next`, `git fetch --tags origin && git merge --no-ff v<version>`, PR into `release/next`, merged with a **merge commit** (a squash loses the tag again).
  Until then rc and beta versions count from the older release; a dispatch whose version is not above the latest one is refused.
- A branch cut before the merge keeps the old base: update it from `release/next` before a beta.

## Homebrew cask

- The cask lives in the tap `GravionLabs/homebrew-tap`; the GravionLabs CI app must be installed there.
- Only a stable release pushes it; a beta dispatch is the dry run (diff, no push) and an rc gets none.

## AUR package

- `poimen-bin` repackages the `.deb`; only a stable version gets one, because `pkgver` cannot hold a `-`.
- `.SRCINFO` is written by the script, not by `makepkg --printsrcinfo` (no `makepkg` on the runner); its output was byte-identical to `makepkg --printsrcinfo` in an Arch container (0.60.0), so keep the field order when you add a field.

## Changelog

- `cliff.toml` keeps `split_commits = false`: a squash merge keeps the branch commits in its body, and reading them listed one change several times.
- Merge commits of the release PR are not conventional and stay filtered.
