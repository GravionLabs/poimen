#!/usr/bin/env bash
# Installs what the videos need on a Linux x86_64 CI runner (the `pre-build` of the Pages build, #2014),
# run at the repository root after `pnpm install`:
#   - ffmpeg (apt, when missing),
#   - Playwright's Chromium with its system libraries for `pnpm videos:app`,
#   - ttyd and vhs for `pnpm videos:console` (release binaries, pinned by version and sha256),
#   - poimen-server, poimen-pty-host and poimen from the latest poimen release (checked against its
#     SHA256SUMS), so no cargo build is needed.
# Everything goes into <bin dir> (default ~/.local/bin), which is added to $GITHUB_PATH when set.
# vhs also needs a Chrome or Chromium; GitHub's Ubuntu runners have one.
# The `pre-build` input of pages.yml stays one call of this script.
set -euo pipefail

bin=${1:-$HOME/.local/bin}
vhs_version=2.0.0
vhs_sha256=d6c9a967824f4e324194c042f40bc692dc8441c0d60028d38ec8cb6f4924293b
ttyd_version=1.7.7
ttyd_sha256=8a217c968aba172e0dbf3f34447218dc015bc4d5e59bf51db2f2cd12b7be4f55
repo=GravionLabs/poimen

[[ $(uname -sm) == "Linux x86_64" ]] || { echo "ci-setup.sh: only Linux x86_64 is supported" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$bin"

fetch() { # <url> <file>
  curl -fsSL --retry 3 -o "$2" "$1"
}

verify() { # <sha256> <file>
  echo "$1  $2" | sha256sum -c --quiet - || { echo "ci-setup.sh: checksum mismatch for $2" >&2; exit 1; }
}

if ! command -v ffmpeg > /dev/null; then
  sudo apt-get update -q
  sudo apt-get install -y -q --no-install-recommends ffmpeg
fi

pnpm exec playwright install --with-deps chromium

fetch "https://github.com/tsl0922/ttyd/releases/download/$ttyd_version/ttyd.x86_64" "$work/ttyd"
verify "$ttyd_sha256" "$work/ttyd"
install -m 755 "$work/ttyd" "$bin/ttyd"

vhs_tar=vhs_${vhs_version}_Linux_x86_64.tar.gz
fetch "https://github.com/charmbracelet/vhs/releases/download/v$vhs_version/$vhs_tar" "$work/$vhs_tar"
verify "$vhs_sha256" "$work/$vhs_tar"
tar -xzf "$work/$vhs_tar" -C "$work"
install -m 755 "$work/vhs_${vhs_version}_Linux_x86_64/vhs" "$bin/vhs"

# The newest stable release whose assets are uploaded (no API token needed). A release that is being built
# can already be public as Latest with no assets yet (#2191), so tags are tried newest first until one has
# the server archive and SHA256SUMS.
found=
for tag in $(git ls-remote --tags --refs "https://github.com/$repo.git" 'v*' | sed 's#.*refs/tags/##' |
  grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -rV | head -n 5); do
  server_tar=poimen-server-${tag#v}-x86_64-unknown-linux-musl.tar.gz
  if fetch "https://github.com/$repo/releases/download/$tag/SHA256SUMS" "$work/SHA256SUMS" 2>/dev/null &&
    fetch "https://github.com/$repo/releases/download/$tag/$server_tar" "$work/$server_tar" 2>/dev/null; then
    found=$tag
    break
  fi
  echo "ci-setup.sh: $tag has no $server_tar or SHA256SUMS yet, trying the release before" >&2
done
[[ -n $found ]] || { echo "ci-setup.sh: none of the five newest releases has its assets" >&2; exit 1; }
tag=$found
(cd "$work" && grep " $server_tar\$" SHA256SUMS | sha256sum -c --quiet -) ||
  { echo "ci-setup.sh: $server_tar does not match SHA256SUMS of $tag" >&2; exit 1; }
# poimen-server finds poimen-pty-host only next to itself, so both land in the same directory.
tar -xzf "$work/$server_tar" -C "$bin" poimen-server poimen-pty-host poimen

[[ -n ${GITHUB_PATH:-} ]] && echo "$bin" >> "$GITHUB_PATH"
echo "ci-setup.sh: vhs $vhs_version, ttyd $ttyd_version and poimen $tag in $bin"
