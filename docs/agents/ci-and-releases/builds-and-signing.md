# Builds and signing

Read before you touch sidecars, the server archive, the portable build or macOS signing.

## Sidecars

- The sidecars are prepared by a TypeScript script run by Node, so Windows needs no bash.
- `agent-scripts` is built from the tag in `Cargo.lock`, so a Renovate bump updates library and binary together.
- For `pnpm tauri dev`, run `scripts/prepare-sidecar.sh --dev` once, or the app does not find `agent-scripts` beside it.

## srt

- A `bun build --compile` binary loads `bunfig.toml` (with `preload`) and `.env` of its working directory unless both are turned off at build time; `srt` starts in agent worktrees, so that would be code outside the sandbox.
- `strip` turns it into plain Bun (`srt --version` then prints Bun's version).
- The Linux builds need glibc: Bun's musl build needs libstdc++ and does not run on glibc hosts.
- It is in no package and not in the server archive (ADR 0044: size); it is only a release asset.
- The Bun license in the asset is fetched from the tag of the Bun that builds, so a Bun update needs no copy in the repository.

## Portable build

- `pnpm portable` is for local use only: no updater, no `PATH` entry, no hooks install, no `.app` bundle on macOS.

## macOS signing

- Tauri signs every `externalBin`, so no list is needed; bare binaries of the server archive are signed separately (`macos-signing.sh sign-binaries`).
- A stable release without the `APPLE_*` secrets fails; rc, beta and fork builds are unsigned with a warning (docs/releasing.md).
