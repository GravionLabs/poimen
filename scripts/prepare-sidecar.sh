#!/usr/bin/env bash
# Builds poimen-server, its PTY host poimen-pty-host (ADR 0009: the server starts every terminal in a host found next
# to its own binary), the poimen CLI (poimen-console, #519) and the agent-scripts runner (ADR 0019 "In the apps":
# the binary of the git dependency of src-tauri/Cargo.toml, so the tag of Cargo.lock, #1316) and copies them to
# src-tauri/binaries/poimen-server-<target-triple>[.exe], poimen-pty-host-<target-triple>[.exe],
# poimen-<target-triple>[.exe] and agent-scripts-<target-triple>[.exe], where Tauri's
# bundle.externalBin (src-tauri/tauri.bundle.conf.json) expects it. Release builds only: the files are not needed by
# `cargo test`, `clippy` or `pnpm tauri dev`, because externalBin lives in the release-only bundle config.
# With POIMEN_CHANNEL=rc (pre-release builds of release.yml) the server is built for the rc channel and copied to
# poimen-server-rc-<target-triple>[.exe], poimen-pty-host-rc-<target-triple>[.exe], poimen-cli-rc-<target-triple>[.exe]
# and agent-scripts-rc-<target-triple>[.exe], the externalBin of src-tauri/tauri.rc.conf.json.
# `--dev` instead builds agent-scripts in the debug profile into src-tauri/target/debug/, next to the poimen-app of
# `pnpm tauri dev`, where the app looks for it first (`agent_scripts_bin.rs`); poimen-server is built there by
# cargo already (a workspace member), agent-scripts is a dependency and is not.
# Usage: scripts/prepare-sidecar.sh [target-triple]   (default: the host triple)
#        scripts/prepare-sidecar.sh --dev
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root/src-tauri"

if [ "${1:-}" = "--dev" ]; then
  cargo build --locked -p agent-scripts --bin agent-scripts
  echo "dev: src-tauri/target/debug/agent-scripts"
  exit 0
fi

target="${1:-$(rustc -vV | sed -n 's/^host: //p')}"
ext=""
case "$target" in *windows*) ext=".exe" ;; esac

case "${POIMEN_CHANNEL:-stable}" in
  "" | stable) name="poimen-server"; host="poimen-pty-host"; cli="poimen"; scripts="agent-scripts" ;;
  rc) name="poimen-server-rc"; host="poimen-pty-host-rc"; cli="poimen-cli-rc"; scripts="agent-scripts-rc" ;;
  *)
    echo "POIMEN_CHANNEL must be stable or rc, not '$POIMEN_CHANNEL'" >&2
    exit 2
    ;;
esac

# agent-scripts is not a workspace member: `-p` builds the package of the lock file (the pinned tag), `--bin` only its
# runner (not the test-only fake-harness).
cargo build --release --locked -p poimen-server -p poimen-pty-host -p poimen-console --target "$target"
cargo build --release --locked -p agent-scripts --bin agent-scripts --target "$target"
mkdir -p binaries
cp "target/$target/release/poimen-server$ext" "binaries/$name-$target$ext"
cp "target/$target/release/poimen-pty-host$ext" "binaries/$host-$target$ext"
cp "target/$target/release/poimen$ext" "binaries/$cli-$target$ext"
cp "target/$target/release/agent-scripts$ext" "binaries/$scripts-$target$ext"
echo "sidecar: src-tauri/binaries/$name-$target$ext"
echo "sidecar: src-tauri/binaries/$host-$target$ext"
echo "sidecar: src-tauri/binaries/$cli-$target$ext"
echo "sidecar: src-tauri/binaries/$scripts-$target$ext"
