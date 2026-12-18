#!/usr/bin/env bash
# macOS code signing and notarization helpers for release.yml (#45).
#
#   macos-signing.sh plan           reads the APPLE_* environment, prints `sign=<true|false>` and
#                                   `notarize=<apple-id|api-key|false>` (one per line, GITHUB_OUTPUT format) and a log
#                                   line on stderr. Without a complete signing set the build is unsigned; with
#                                   POIMEN_REQUIRE_SIGNING=true (stable releases) that is an error instead.
#   macos-signing.sh verify <app> [notarized]
#                                   codesign --verify (app and every executable in Contents/MacOS, hardened runtime),
#                                   spctl --assess (Gatekeeper) and, when notarized, xcrun stapler validate.
#   macos-signing.sh sign-binaries <dir>
#                                   signs every file directly in <dir> (the binaries of a server archive) with the
#                                   hardened runtime (srt and srt-rc also with src-tauri/entitlements.plist: Bun
#                                   compiles JavaScript at run time), verifies the signatures and notarizes a zip of them. Credentials
#                                   as for `plan`: without them it warns and leaves the files as they are, with
#                                   POIMEN_REQUIRE_SIGNING=true it fails. A bare binary cannot be stapled; Gatekeeper
#                                   checks it online.
#   macos-signing.sh sign-file <file>
#                                   signs one file the same way, without notarizing: srt before `tauri build`, which
#                                   notarizes it as part of the app. Needs the signing variables.
#
# Signing needs APPLE_CERTIFICATE (base64 .p12), APPLE_CERTIFICATE_PASSWORD and APPLE_SIGNING_IDENTITY.
# Notarization needs APPLE_ID + APPLE_PASSWORD + APPLE_TEAM_ID, or APPLE_API_ISSUER + APPLE_API_KEY + a key file
# (APPLE_API_KEY_PATH). See docs/releasing.md.
set -euo pipefail

plan() { # [<what is signed, for the log>]
  local what=${1:-macOS bundle}
  local sign=false notarize=false reason=""
  if [[ -n "${APPLE_CERTIFICATE:-}" && -n "${APPLE_CERTIFICATE_PASSWORD:-}" && -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
    sign=true
    if [[ -n "${APPLE_API_ISSUER:-}" && -n "${APPLE_API_KEY:-}" && -n "${APPLE_API_KEY_PATH:-}" ]]; then
      notarize=api-key
    elif [[ -n "${APPLE_ID:-}" && -n "${APPLE_PASSWORD:-}" && -n "${APPLE_TEAM_ID:-}" ]]; then
      notarize=apple-id
    else
      reason="signing secrets are set but no notarization credentials (APPLE_ID, APPLE_PASSWORD, APPLE_TEAM_ID or APPLE_API_ISSUER, APPLE_API_KEY, APPLE_API_KEY_PATH)"
    fi
  else
    reason="no signing secrets (APPLE_CERTIFICATE, APPLE_CERTIFICATE_PASSWORD, APPLE_SIGNING_IDENTITY)"
  fi
  if [[ -n "$reason" && "${POIMEN_REQUIRE_SIGNING:-}" == true ]]; then
    echo "::error::macOS signing is required for this release but $reason" >&2
    return 1
  fi
  if [[ "$sign" == false ]]; then
    echo "::warning::$what will be UNSIGNED: $reason" >&2
  elif [[ "$notarize" == false ]]; then
    echo "::warning::$what will be signed but NOT notarized: $reason" >&2
  else
    echo "$what will be signed and notarized ($notarize)" >&2
  fi
  echo "sign=$sign"
  echo "notarize=$notarize"
}

verify_binary() { # <binary>: a valid signature with the hardened runtime
  local info
  codesign --verify --strict "$1" || return 1
  info=$(codesign -dv "$1" 2>&1) || return 1
  [[ "$info" == *flags=*runtime* ]] || { echo "no hardened runtime: $1" >&2; return 1; }
}

verify() {
  local app=${1:?usage: verify <app> [notarized]} notarized=${2:-false} bin
  [[ -d "$app" ]] || { echo "not an app bundle: $app" >&2; return 1; }
  codesign --verify --deep --strict --verbose=2 "$app"
  # Tauri signs the sidecars (poimen-server, poimen-pty-host, poimen) with the app; each needs the hardened runtime
  # for notarization.
  for bin in "$app"/Contents/MacOS/*; do
    [[ -f "$bin" ]] || continue
    verify_binary "$bin"
  done
  spctl --assess --type execute --verbose=2 "$app"
  if [[ "$notarized" == true || "$notarized" == apple-id || "$notarized" == api-key ]]; then
    xcrun stapler validate "$app"
  else
    echo "not notarized: skipping stapler validate"
  fi
}

work="" # temporary directory of sign-binaries: the keychain, the certificate and the zip
cleanup() {
  [[ -n "$work" ]] || return 0
  # Also takes the keychain off the search list.
  security delete-keychain "$work/sign.keychain-db" > /dev/null 2>&1 || true
  rm -rf "${work:?}"
}

# Imports APPLE_CERTIFICATE into a keychain of its own, which `cleanup` deletes.
import_certificate() {
  local keychain="$work/sign.keychain-db" password line
  local search=("$keychain")
  password=$(openssl rand -hex 16)
  (umask 077 && printf '%s' "$APPLE_CERTIFICATE" | base64 --decode > "$work/cert.p12")
  security create-keychain -p "$password" "$keychain"
  security set-keychain-settings -lut 3600 "$keychain"
  security unlock-keychain -p "$password" "$keychain"
  security import "$work/cert.p12" -k "$keychain" -P "$APPLE_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
  # Without this codesign asks for the keychain password in a dialog.
  security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" > /dev/null
  # codesign finds the identity only in a keychain of the search list; the existing ones stay in it.
  while IFS= read -r line; do
    line=${line#*\"}
    line=${line%\"*}
    [[ -z "$line" ]] || search+=("$line")
  done < <(security list-keychains -d user)
  security list-keychains -d user -s "${search[@]}"
}

notarize() { # <apple-id|api-key> <zip>
  local auth out id
  if [[ "$1" == api-key ]]; then
    auth=(--key "$APPLE_API_KEY_PATH" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER")
  else
    auth=(--apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID")
  fi
  out=$(xcrun notarytool submit "$2" "${auth[@]}" --wait --timeout 30m --output-format json) ||
    { echo "notarytool failed: $out" >&2; return 1; }
  echo "$out"
  # notarytool can exit 0 for a rejected submission: only its status counts.
  if ! grep -Eq '"status" *: *"Accepted"' <<< "$out"; then
    echo "the notarization was not accepted" >&2
    id=$(sed -nE 's/.*"id" *: *"([^"]+)".*/\1/p' <<< "$out")
    [[ -z "$id" ]] || xcrun notarytool log "$id" "${auth[@]}" >&2 || true
    return 1
  fi
}

sign_one() { # <binary>: needs the keychain of import_certificate
  local entitlements=()
  case "${1##*/}" in
    srt | srt-rc | srt-*-apple-darwin | srt-rc-*-apple-darwin)
      entitlements=(--entitlements "$(dirname "${BASH_SOURCE[0]}")/../src-tauri/entitlements.plist")
      ;;
  esac
  # ${a[@]+...}: the bash 3.2 of macOS calls an empty array unbound under `set -u`.
  codesign --force --options runtime --timestamp --keychain "$work/sign.keychain-db" \
    ${entitlements[@]+"${entitlements[@]}"} --sign "$APPLE_SIGNING_IDENTITY" "$1"
}

sign_file() {
  local file=${1:?usage: sign-file <file>}
  [[ -f "$file" ]] || { echo "not a file: $file" >&2; return 1; }
  : "${APPLE_CERTIFICATE:?}" "${APPLE_CERTIFICATE_PASSWORD:?}" "${APPLE_SIGNING_IDENTITY:?}"
  trap cleanup EXIT
  work=$(mktemp -d)
  import_certificate
  sign_one "$file"
  verify_binary "$file"
}

sign_binaries() {
  local dir=${1:?usage: sign-binaries <dir>} planned method bin
  local bins=()
  [[ -d "$dir" ]] || { echo "not a directory: $dir" >&2; return 1; }
  for bin in "$dir"/*; do
    if [[ -f "$bin" && ! -L "$bin" ]]; then bins+=("$bin"); fi
  done
  ((${#bins[@]} > 0)) || { echo "no binaries in $dir" >&2; return 1; }
  planned=$(plan "macOS binaries") || return 1
  [[ "$planned" == *sign=true* ]] || return 0
  method=${planned##*notarize=}

  trap cleanup EXIT
  work=$(mktemp -d)
  import_certificate
  for bin in "${bins[@]}"; do sign_one "$bin"; done
  for bin in "${bins[@]}"; do verify_binary "$bin"; done
  [[ "$method" != false ]] || return 0
  zip -q -j "$work/binaries.zip" "${bins[@]}"
  notarize "$method" "$work/binaries.zip"
}

case "${1:-}" in
  plan) plan ;;
  verify) shift; verify "$@" ;;
  sign-binaries) shift; sign_binaries "$@" ;;
  sign-file) shift; sign_file "$@" ;;
  *) echo "usage: macos-signing.sh plan | verify <app> [notarized] | sign-binaries <dir> | sign-file <file>" >&2; exit 2 ;;
esac
