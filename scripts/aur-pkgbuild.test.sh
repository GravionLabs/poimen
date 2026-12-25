#!/usr/bin/env bash
# Tests scripts/aur-pkgbuild.sh: run `bash scripts/aur-pkgbuild.test.sh`.
# The checks pass their values as positional arguments to bash -c, so the single quotes are intended.
# shellcheck disable=SC2016,SC2154 # SC2154: the PKGBUILD sourced below sets pkgname.
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/aur-pkgbuild.sh"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
failures=0

check() { # <name> <condition...>
  local name=$1
  shift
  if "$@"; then echo "ok   $name"; else echo "FAIL $name"; failures=$((failures + 1)); fi
}

sha=$(printf 'a%.0s' {1..64})
bash "$script" 1.2.3 "$sha" "$work/out"
pkgbuild=$(< "$work/out/PKGBUILD")
srcinfo=$(< "$work/out/.SRCINFO")

check "names the package poimen-bin" grep -qx 'pkgname=poimen-bin' <<< "$pkgbuild"
check "sets the version" grep -qx 'pkgver=1.2.3' <<< "$pkgbuild"
check "starts at pkgrel 1" grep -qx 'pkgrel=1' <<< "$pkgbuild"
check "is x86_64 only" grep -qx "arch=('x86_64')" <<< "$pkgbuild"
check "is MIT OR Apache-2.0 licensed" grep -qx "license=('MIT OR Apache-2.0')" <<< "$pkgbuild"
check "depends on what the deb needs" \
  grep -qx "depends=('webkit2gtk-4.1' 'gtk3' 'libayatana-appindicator')" <<< "$pkgbuild"
check "wants openssh optionally" grep -qx "optdepends=('openssh: remote machines over SSH')" <<< "$pkgbuild"
check "provides poimen" grep -qx "provides=('poimen')" <<< "$pkgbuild"
check "conflicts with poimen" grep -qx "conflicts=('poimen')" <<< "$pkgbuild"
check "downloads the amd64 deb of the release tag" grep -qF \
  'source_x86_64=("poimen_${pkgver}_amd64.deb::https://github.com/GravionLabs/poimen/releases/download/v${pkgver}/poimen_${pkgver}_amd64.deb")' \
  <<< "$pkgbuild"
check "checks the sha256" grep -qx "sha256sums_x86_64=('$sha')" <<< "$pkgbuild"
check "extracts the deb data into pkgdir" grep -qF 'bsdtar -xf "$srcdir"/data.tar.* -C "$pkgdir"' <<< "$pkgbuild"
check "is valid bash" bash -n "$work/out/PKGBUILD"

# The expected .SRCINFO, printed from the variables the PKGBUILD itself sets (what `makepkg --printsrcinfo` reads).
expected=$(
  # shellcheck disable=SC1091 # the variables come from the generated PKGBUILD.
  source "$work/out/PKGBUILD"
  echo "pkgbase = $pkgname"
  for field in pkgdesc pkgver pkgrel url; do printf '\t%s = %s\n' "$field" "${!field}"; done
  for field in arch license depends optdepends provides conflicts options source_x86_64 sha256sums_x86_64; do
    declare -n values=$field
    for value in "${values[@]}"; do printf '\t%s = %s\n' "$field" "$value"; done
    unset -n values
  done
  echo
  echo "pkgname = $pkgname"
)
check ".SRCINFO matches the PKGBUILD" test "$srcinfo" = "$expected"
check ".SRCINFO has the expanded version and checksum" grep -qxF \
  "$(printf '\tsource_x86_64 = poimen_1.2.3_amd64.deb::https://github.com/GravionLabs/poimen/releases/download/v1.2.3/poimen_1.2.3_amd64.deb')" \
  <<< "$srcinfo"
check ".SRCINFO sets the sha256" grep -qxF "$(printf '\tsha256sums_x86_64 = %s' "$sha")" <<< "$srcinfo"

check "refuses an rc version" bash -c '! bash "$1" 1.2.3-rc004 "$2" "$3" 2> /dev/null' _ "$script" "$sha" "$work/rc"
check "refuses a beta version" bash -c '! bash "$1" 1.2.3-beta012 "$2" "$3" 2> /dev/null' _ "$script" "$sha" "$work/b"
check "refuses a v prefix" bash -c '! bash "$1" v1.2.3 "$2" "$3" 2> /dev/null' _ "$script" "$sha" "$work/v"
check "refuses a short sha256" bash -c '! bash "$1" 1.2.3 abc "$2" 2> /dev/null' _ "$script" "$work/s"
check "refuses an upper-case sha256" bash -c '! bash "$1" 1.2.3 "${2^^}" "$3" 2> /dev/null' _ "$script" "$sha" "$work/u"
check "refuses a missing outdir" bash -c '! bash "$1" 1.2.3 "$2" 2> /dev/null' _ "$script" "$sha"
check "writes nothing when refused" test ! -e "$work/rc" -a ! -e "$work/s"

((failures == 0)) || {
  echo "$failures failed"
  exit 1
}
echo "all passed"
