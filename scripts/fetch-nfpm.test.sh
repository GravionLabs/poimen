#!/usr/bin/env bash
# Tests scripts/fetch-nfpm.sh: run `bash scripts/fetch-nfpm.test.sh`. Needs no network.
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/fetch-nfpm.sh"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
failures=0

check() { # <name> <condition...>
  local name=$1
  shift
  if "$@"; then echo "ok   $name"; else echo "FAIL $name"; failures=$((failures + 1)); fi
}

# An archive that is not the pinned one, served from a folder in place of the release.
mkdir "$tmp/served" "$tmp/out"
printf '#!/bin/sh\ntouch "%s/ran"\n' "$tmp" > "$tmp/nfpm"
chmod +x "$tmp/nfpm"
for arch in x86_64 arm64; do tar -C "$tmp" -czf "$tmp/served/nfpm_2.41.1_Linux_$arch.tar.gz" nfpm; done

for arch in amd64 arm64; do
  code=0
  NFPM_BASE_URL="file://$tmp/served" bash "$script" "$arch" "$tmp/out" > "$tmp/log" 2>&1 || code=$?
  check "$arch: a replaced archive fails" test "$code" -eq 1
  check "$arch: the failure names the checksum" grep -q "checksum mismatch" "$tmp/log"
  check "$arch: nothing is unpacked" test ! -e "$tmp/out/nfpm"
done
check "an unknown architecture exits 2" bash -c 'bash "$0" riscv64 "$1" 2>/dev/null; test $? -eq 2' "$script" "$tmp/out"

if [ "$failures" -ne 0 ]; then echo "$failures failed"; exit 1; fi
echo "all passed"
