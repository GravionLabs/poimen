#!/usr/bin/env bash
# Puts the own Apple Distribution certificate and the App Store profile of the phone app where export.sh
# re-signs with them (mobile/README.md, "TestFlight").
# Usage: keychain.sh create|delete [<dir>]; <dir> defaults to $RUNNER_TEMP/poimen-signing.
# create: environment IOS_DISTRIBUTION_P12_BASE64, IOS_DISTRIBUTION_P12_PASSWORD, IOS_PROFILE_PHONE_BASE64.
#   Prints IOS_RESIGN_KEYCHAIN and IOS_PROFILE_APP as KEY=value lines for $GITHUB_ENV; everything else goes
#   to stderr.
# delete: removes the keychain and the folder; succeeds when they are gone already.
# No secret goes on a command line or into the output. Runs with the bash 3.2 of macOS.
set -euo pipefail

fail() {
  echo "keychain.sh: $*" >&2
  exit 1
}

[ "$#" -ge 1 ] && [ "$#" -le 2 ] || fail "usage: keychain.sh create|delete [<dir>]"
command="$1"
dir="${2:-${RUNNER_TEMP:+$RUNNER_TEMP/poimen-signing}}"
[ -n "$dir" ] || fail "no folder: pass one or set RUNNER_TEMP"
case "$dir" in *$'\n'* | *=*) fail "the folder has a newline or = in its path" ;; esac
keychain="$dir/poimen-signing.keychain-db"

delete() {
  if [ -e "$keychain" ]; then
    security delete-keychain "$keychain" > /dev/null 2>&1 || true
  fi
  rm -rf -- "$dir"
}

# step <name> <command...>: security prints the name of the certificate, so its output is never shown.
step() {
  local name="$1"
  shift
  echo "$name" >&2
  "$@" > "$dir/log" 2>&1 || fail "failed: $name"
}

# decode <variable> <file>
# The base64 of macOS exits 0 for invalid input and writes garbage, so the value is checked first.
decode() {
  local data
  data="$(printf '%s' "${!1}" | tr -d '[:space:]')"
  [[ $data =~ ^[A-Za-z0-9+/]+={0,2}$ ]] && [ $((${#data} % 4)) -eq 0 ] &&
    printf '%s' "$data" | base64 --decode > "$2" 2> /dev/null || fail "$1 is not base64"
}

create() {
  local missing="" name password line pem
  for name in IOS_DISTRIBUTION_P12_BASE64 IOS_DISTRIBUTION_P12_PASSWORD \
    IOS_PROFILE_PHONE_BASE64; do
    [ -n "${!name:-}" ] || missing="$missing $name"
  done
  [ -z "$missing" ] || fail "not set:$missing"
  [ ! -e "$dir" ] || fail "the folder is there already; run keychain.sh delete first"

  umask 077
  mkdir -p -- "$dir"
  dir="$(cd -- "$dir" && pwd -P)"
  keychain="$dir/poimen-signing.keychain-db"
  # A failed create leaves nothing behind.
  trap '[ "$?" -eq 0 ] || delete' EXIT

  decode IOS_PROFILE_PHONE_BASE64 "$dir/app.mobileprovision"

  # security import takes the password of a .p12 only as an argument, so the .p12 is wrapped again with
  # the random password of the keychain; openssl reads both from the environment. The legacy algorithms
  # are the ones security import reads. The open key stays in memory and pipes, never in a file.
  password="$(openssl rand -hex 24)"
  if ! pem="$(printf '%s' "$IOS_DISTRIBUTION_P12_BASE64" | base64 --decode 2> /dev/null |
    openssl pkcs12 -passin env:IOS_DISTRIBUTION_P12_PASSWORD -nodes 2> /dev/null)" ||
    ! KEYCHAIN_PASSWORD="$password" openssl pkcs12 -export -passout env:KEYCHAIN_PASSWORD \
      -in <(printf '%s\n' "$pem") -inkey <(printf '%s\n' "$pem") \
      -keypbe PBE-SHA1-3DES -certpbe PBE-SHA1-3DES -macalg sha1 -out "$dir/identity.p12" 2> /dev/null; then
    fail "IOS_DISTRIBUTION_P12_BASE64 does not open with IOS_DISTRIBUTION_P12_PASSWORD"
  fi
  pem=""

  step "Create the keychain" security create-keychain -p "$password" "$keychain"
  step "Lock it after 6 hours" security set-keychain-settings -lut 21600 "$keychain"
  step "Unlock it" security unlock-keychain -p "$password" "$keychain"
  step "Import the certificate for codesign" security import "$dir/identity.p12" -k "$keychain" \
    -f pkcs12 -P "$password" -T /usr/bin/codesign
  rm -f -- "$dir/identity.p12"
  # Without it codesign asks for the password of the keychain in a dialog.
  step "Let codesign use the key" security set-key-partition-list -S apple-tool:,apple: -s \
    -k "$password" "$keychain"

  local list=("$keychain")
  while IFS= read -r line; do
    line="${line#"${line%%[![:space:]]*}"}"
    line="${line#\"}"
    line="${line%\"}"
    [ -z "$line" ] || list+=("$line")
  done < <(security list-keychains -d user)
  step "Add it to the search list" security list-keychains -d user -s "${list[@]}"
  rm -f -- "$dir/log"

  printf 'IOS_RESIGN_KEYCHAIN=%s\nIOS_PROFILE_APP=%s\n' "$keychain" "$dir/app.mobileprovision"
}

case "$command" in
  create) create ;;
  delete) delete ;;
  *) fail "usage: keychain.sh create|delete [<dir>]" ;;
esac
