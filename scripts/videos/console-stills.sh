#!/usr/bin/env bash
# pnpm screenshots:console: the stills of the console for the guide, in a dark and a light theme,
# against the same throwaway poimen-server as the console video (console-env.sh):
#   site/public/screenshots/console-tui-<dark|light>.png  the TUI while the api agent asks a permission
#   site/public/screenshots/console-cli-<dark|light>.png  the CLI answering that permission
#                                                         (`poimen status`, `poimen send`), cropped
# The TUI still is also the poster of the console video. Unlike the video, the stills are committed.
# Needs vhs, ttyd, ffmpeg, poimen-server, poimen-pty-host and poimen on PATH (scripts/videos/ci-setup.sh).
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
missing=()
for tool in vhs ttyd ffmpeg poimen-server poimen-pty-host poimen; do
  command -v "$tool" > /dev/null || missing+=("$tool")
done
if ((${#missing[@]})); then
  echo "screenshots:console: not on PATH: ${missing[*]} (scripts/videos/ci-setup.sh installs them)" >&2
  exit 1
fi

cd "$root"
for theme in dark light; do
  case $theme in
    dark) vhs_theme="Catppuccin Mocha" ;;
    light) vhs_theme="Catppuccin Latte" ;;
  esac
  # A short path: a Unix socket path has a limit of about 100 bytes.
  tmp=$(mktemp -d "${TMPDIR:-/tmp}/poimen-stills.XXXXXX")
  tape=$tmp/stills.tape
  # The tape of console.tape's size and font, so the stills match the video.
  cat > "$tape" << EOF
Set Shell bash
Set Width 1200
Set Height 700
Set FontSize 15
Set Padding 12
Set Theme "$vhs_theme"
# Fast, so the CLI answers before the api agent stops waiting for its answer (8 s).
Set TypingSpeed 20ms

Hide
Type "export PS1='\$ '"
Enter
Type "bash scripts/videos/console-env.sh tui"
Enter
Wait+Screen@10s /demo-api/
Show
# api asks its permission after about 5 s, docs and tests still work.
Sleep 6s
Screenshot site/public/screenshots/console-tui-$theme.png

Hide
Ctrl+B
Type "d"
Sleep 1s
Type "clear"
Enter
Show
Type "poimen status t2"
Enter
Sleep 1s
Type "poimen send t2 --enter y"
Enter
Sleep 1s
Type "poimen status t2"
Enter
Sleep 1s
Screenshot "$tmp/cli.png"
EOF
  (
    trap 'rm -rf "$tmp"' EXIT
    export POIMEN_SOCKET=$tmp/run/server.sock POIMEN_STATE_DIR=$tmp/state
    bash scripts/videos/console-env.sh run -- vhs "$tape"
    # The shell uses the top of the window only.
    ffmpeg -loglevel error -y -i "$tmp/cli.png" -vf crop=1200:200:0:0 "site/public/screenshots/console-cli-$theme.png"
  )
done
ls -l site/public/screenshots/console-{tui,cli}-{dark,light}.png
