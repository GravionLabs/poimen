# Builds and signing

Read before you touch sidecars, the server archive, the portable build or macOS signing.

## Sidecars

- The sidecars are prepared by a TypeScript script run by Node, so Windows needs no bash.
- `agent-scripts` is built from the tag in `Cargo.lock`, so a Renovate bump updates library and binary together.
- For `pnpm tauri dev`, run `scripts/prepare-sidecar.sh --dev` once, or the app does not find `agent-scripts` beside it.

## Portable build

- `pnpm portable` is for local use only: no updater, no `PATH` entry, no hooks install, no `.app` bundle on macOS.

## macOS signing

- Tauri signs every `externalBin`, so no list is needed; bare binaries of the server archive are signed separately (`macos-signing.sh sign-binaries`).
- A stable release without the `APPLE_*` secrets fails; rc, beta and fork builds are unsigned with a warning (docs/releasing.md).
