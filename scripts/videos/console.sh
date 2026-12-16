#!/usr/bin/env bash
# pnpm videos:console: renders site/tapes/console.tape into site/public/videos/console.{webm,mp4,gif}
# against a throwaway poimen-server (console-env.sh) in a temporary directory.
# Needs vhs, ttyd and ffmpeg, and poimen-server, poimen-pty-host and poimen on PATH.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
missing=()
for tool in vhs ttyd ffmpeg poimen-server poimen-pty-host poimen; do
  command -v "$tool" > /dev/null || missing+=("$tool")
done
if ((${#missing[@]})); then
  echo "videos:console: not on PATH: ${missing[*]} (scripts/videos/ci-setup.sh installs them)" >&2
  exit 1
fi

# A short path: a Unix socket path has a limit of about 100 bytes.
tmp=$(mktemp -d "${TMPDIR:-/tmp}/poimen-video.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
export POIMEN_SOCKET=$tmp/run/server.sock POIMEN_STATE_DIR=$tmp/state

cd "$root"
mkdir -p site/public/videos
rm -f site/public/videos/console.{webm,mp4,gif}
bash scripts/videos/console-env.sh run -- vhs site/tapes/console.tape

outputs=(site/public/videos/console.{webm,mp4,gif})
for file in "${outputs[@]}"; do
  [[ -s $file ]] || { echo "videos:console: vhs wrote no $file" >&2; exit 1; }
done
# The size budget of the videos (#2012), once it exists.
if [[ -f scripts/videos/budget.mjs ]]; then
  node scripts/videos/budget.mjs "${outputs[@]}"
fi
ls -l "${outputs[@]}"
