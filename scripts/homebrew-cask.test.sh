#!/usr/bin/env bash
# Tests scripts/homebrew-cask.sh: run `bash scripts/homebrew-cask.test.sh` (release.yml runs it before it uses the script).
# The checks pass their values as positional arguments to bash -c, so the single quotes are intended.
# shellcheck disable=SC2016
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/homebrew-cask.sh"
failures=0

check() { # <name> <condition...>
  local name=$1
  shift
  if "$@"; then echo "ok   $name"; else echo "FAIL $name"; failures=$((failures + 1)); fi
}

sha=$(printf 'a%.0s' {1..64})
cask=$(bash "$script" 1.2.3 "$sha")

check "names the cask poimen" grep -qx 'cask "poimen" do' <<< "$cask"
check "sets the version" grep -qx '  version "1.2.3"' <<< "$cask"
check "sets the sha256" grep -qx "  sha256 \"$sha\"" <<< "$cask"
check "points at the arm64 dmg of the release tag" grep -qF 'releases/download/v#{version}/poimen_#{version}_aarch64.dmg"' <<< "$cask"
check "installs the app" grep -qx '  app "poimen.app"' <<< "$cask"
check "links the console onto the PATH" grep -qF 'binary "#{appdir}/poimen.app/Contents/MacOS/poimen"' <<< "$cask"
check "leaves updates to the app" grep -qx '  auto_updates true' <<< "$cask"
check "requires Apple Silicon" grep -qx '  depends_on arch: :arm64' <<< "$cask"
check "is macOS only (brew style Homebrew/OSDependsOn)" grep -qx '  depends_on :macos' <<< "$cask"
check "ends the cask" test "$(tail -n 1 <<< "$cask")" = end

check "refuses an rc version" bash -c '! bash "$1" 1.2.3-rc004 "$2" 2> /dev/null' _ "$script" "$sha"
check "refuses a beta version" bash -c '! bash "$1" 1.2.3-beta012 "$2" 2> /dev/null' _ "$script" "$sha"
check "refuses a short sha256" bash -c '! bash "$1" 1.2.3 abc 2> /dev/null' _ "$script"
check "refuses a missing sha256" bash -c '! bash "$1" 1.2.3 2> /dev/null' _ "$script"

((failures == 0)) || { echo "$failures failed"; exit 1; }
echo "all passed"
