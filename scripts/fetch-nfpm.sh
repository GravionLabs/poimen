#!/usr/bin/env bash
# Downloads nfpm for Linux and unpacks it to <out>/nfpm, only when the archive has the pinned checksum: the packages it
# builds are released and attested. Usage: scripts/fetch-nfpm.sh <amd64|arm64> <out-dir>
# For a new version, take both checksums from the release's checksums.txt.
set -euo pipefail

version=2.41.1
if [ $# -ne 2 ]; then
  echo "usage: fetch-nfpm.sh <amd64|arm64> <out-dir>" >&2
  exit 2
fi
case "$1" in
  amd64) arch=x86_64 sum=b3cf95aa6dabed836d09ad7f0c190a13c74c5b1304db60846f0f702ee407f430 ;;
  arm64) arch=arm64 sum=17350a838c8e2c422c6e573ed379b18424565d2de8a2b1cb1b20211976124eb5 ;;
  *) echo "fetch-nfpm.sh: no nfpm for $1" >&2; exit 2 ;;
esac
out=$2

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
name="nfpm_${version}_Linux_$arch.tar.gz"
curl -fsSL -o "$tmp/$name" "${NFPM_BASE_URL:-https://github.com/goreleaser/nfpm/releases/download/v$version}/$name"
if command -v sha256sum > /dev/null; then got=$(sha256sum "$tmp/$name"); else got=$(shasum -a 256 "$tmp/$name"); fi
if [ "${got%% *}" != "$sum" ]; then
  echo "fetch-nfpm.sh: checksum mismatch for $name: ${got%% *}" >&2
  exit 1
fi
mkdir -p "$out"
tar -C "$out" -xzf "$tmp/$name" nfpm
