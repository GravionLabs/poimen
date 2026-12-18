# Builds and signing

Read before you touch sidecars, the server archive, the portable build or macOS signing.

## Sidecars

- The sidecars are prepared by a TypeScript script run by Node, so Windows needs no bash.
- `agent-scripts` is built from the tag in `Cargo.lock`, so a Renovate bump updates library and binary together.
- For `pnpm tauri dev`, run `scripts/prepare-sidecar.sh --dev` once, or the app does not find `agent-scripts` beside it.

## srt

- A `bun build --compile` binary loads `bunfig.toml` (with `preload`) and `.env` of its working directory unless both are turned off at build time; `srt` starts in agent worktrees, so that would be code outside the sandbox.
- `strip` turns it into plain Bun (`srt --version` then prints Bun's version): the AppImage is built with `NO_STRIP`.
  `patchelf --set-rpath` does no harm.
- It is a glibc binary (Bun's musl build does not run on glibc hosts), also in the otherwise static server archive.
  The install from the app leaves it out on a host where it does not run (musl, no `/lib64` loader).
- It is no sidecar of `prepare-sidecar.mts`, so local, portable and organization builds need no Bun and have no `srt`; `release.yml` adds it with the `tauri.srt*.conf.json` overlays.
- Tauri applies `bundle.macOS.entitlements` to every binary it signs, so it is not set.
  On macOS `srt` is signed with the entitlements first and added with `bundle.macOS.files`, which Tauri's bundler copies and does not sign again (`tauri-bundler` 2.12, `bundle/macos/app.rs`).

## Portable build

- `pnpm portable` is for local use only: no updater, no `PATH` entry, no hooks install, no `.app` bundle on macOS.

## macOS signing

- Tauri signs every `externalBin`, so no list is needed (`srt` on macOS is none, see above); bare binaries of the server archive are signed separately (`macos-signing.sh sign-binaries`).
- A stable release without the `APPLE_*` secrets fails; rc, beta and fork builds are unsigned with a warning (docs/releasing.md).
