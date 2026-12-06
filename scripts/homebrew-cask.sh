#!/usr/bin/env bash
# Prints the Homebrew cask Casks/poimen.rb of GravionLabs/homebrew-tap for a stable release (#1025).
#
# usage: homebrew-cask.sh <version> <sha256 of poimen_<version>_aarch64.dmg>
#
# The cask installs the arm64 .dmg of the GitHub release and links the console inside the app onto the PATH
# (`binary`). The app updates itself (Tauri updater), so `auto_updates true`: `brew upgrade` leaves it alone unless
# `--greedy`. Only a numeric version is accepted: rc and beta builds get no cask. release.yml (job `homebrew`)
# writes the output into the tap; tested by scripts/homebrew-cask.test.sh.
set -euo pipefail

version=${1:?usage: homebrew-cask.sh <version> <sha256>}
sha256=${2:?usage: homebrew-cask.sh <version> <sha256>}

[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || {
  echo "not a stable version: $version" >&2
  exit 1
}
[[ $sha256 =~ ^[0-9a-f]{64}$ ]] || {
  echo "not a sha256: $sha256" >&2
  exit 1
}

cat << EOF
cask "poimen" do
  version "$version"
  sha256 "$sha256"

  url "https://github.com/GravionLabs/poimen/releases/download/v#{version}/poimen_#{version}_aarch64.dmg"
  name "poimen"
  desc "Coordinates AI coding agent sessions in terminals"
  homepage "https://gravionlabs.github.io/poimen/"

  livecheck do
    url :url
    strategy :github_latest
  end

  auto_updates true
  depends_on arch: :arm64
  depends_on :macos

  app "poimen.app"
  binary "#{appdir}/poimen.app/Contents/MacOS/poimen"

  zap trash: [
    "~/.config/poimen",
    "~/.local/state/poimen",
    "~/Library/Application Support/dev.gravionlabs.poimen",
    "~/Library/Caches/dev.gravionlabs.poimen",
    "~/Library/Saved Application State/dev.gravionlabs.poimen.savedState",
    "~/Library/WebKit/dev.gravionlabs.poimen",
  ]
end
EOF
