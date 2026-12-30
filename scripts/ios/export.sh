#!/usr/bin/env bash
# Signs an unsigned archive, exports the IPA for App Store Connect and checks it (mobile/README.md, "TestFlight").
# Uploads nothing.
# Usage: export.sh <xcarchive> <out>
# Environment: IOS_ASC_KEY_ID, IOS_ASC_ISSUER_ID, IOS_ASC_KEY_CONTENT (text of the .p8), APPLE_TEAM_ID;
# to re-sign with the own certificate also IOS_RESIGN_KEYCHAIN and IOS_PROFILE_APP, as keychain.sh create
# prints them.
# Runs with the bash 3.2 of macOS.
set -euo pipefail

fail() {
  echo "export.sh: $*" >&2
  exit 1
}

missing=()
for name in IOS_ASC_KEY_ID IOS_ASC_ISSUER_ID IOS_ASC_KEY_CONTENT APPLE_TEAM_ID; do
  [ -n "${!name:-}" ] || missing+=("$name")
done
[ "${#missing[@]}" -eq 0 ] || fail "not set: ${missing[*]}"

# All three or none.
resign=""
for name in IOS_RESIGN_KEYCHAIN IOS_PROFILE_APP; do
  if [ -n "${!name:-}" ]; then
    [ -f "${!name}" ] || fail "$name names no file"
    resign="$resign $name"
  fi
done
case "$resign" in
  "" | " IOS_RESIGN_KEYCHAIN IOS_PROFILE_APP") ;;
  *) fail "set both or none of IOS_RESIGN_KEYCHAIN, IOS_PROFILE_APP (set:$resign)" ;;
esac

[ "$#" -eq 2 ] || fail "usage: export.sh <xcarchive> <out>"
[ -d "$1" ] || fail "the archive is not a directory"
archive="$(cd -- "$1" && pwd -P)"
here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
apple="$here/../../mobile/src-tauri/gen/apple"

app="$archive/Products/Applications/poimen.app"
[ -d "$app" ] || fail "the archive has no poimen.app"

mkdir -p -- "$2"
out="$(cd -- "$2" && pwd -P)"
for old in "$out"/*.ipa; do
  [ ! -e "$old" ] || fail "the output folder already holds an IPA"
done

umask 077
work="$(mktemp -d "${TMPDIR:-/tmp}/poimen-ios-export.XXXXXX")"
trap 'rm -rf -- "$work"' EXIT

key="$work/AuthKey.p8"
printf '%s\n' "$IOS_ASC_KEY_CONTENT" > "$key"
# No child process gets the key through its environment.
unset IOS_ASC_KEY_CONTENT

# What the output never shows. macOS tools may print /private/var as /var.
secrets=("$archive" "${archive#/private}" "$key" "${key#/private}" \
  "$IOS_ASC_KEY_ID" "$IOS_ASC_ISSUER_ID" "$APPLE_TEAM_ID")
while IFS= read -r line; do
  case "$line" in '' | -----*) ;; *) secrets+=("$line") ;; esac
done < "$key"

redact() {
  local line secret
  while IFS= read -r line || [ -n "$line" ]; do
    for secret in "${secrets[@]}"; do
      line="${line//"$secret"/***}"
    done
    printf '%s\n' "$line"
  done
}

# run <step> <command...>: xcodebuild and codesign print paths and key arguments, so their output is
# shown only after a failure and redacted.
run() {
  local step="$1"
  shift
  echo "$step"
  if ! "$@" > "$work/log" 2>&1; then
    redact < "$work/log" >&2
    fail "failed: $step"
  fi
}

# The export reads the entitlements from the signature in the archive, so the app gets an ad-hoc one.
run "Sign the app ad hoc" codesign --force --sign - \
  --entitlements "$apple/poimen-mobile_iOS/poimen-mobile_iOS.entitlements" "$app"

run "Write the export options" node "$here/export-options.mjs" "$APPLE_TEAM_ID" "$work/ExportOptions.plist"
run "Export the IPA" xcodebuild -exportArchive \
  -archivePath "$archive" \
  -exportPath "$out" \
  -exportOptionsPlist "$work/ExportOptions.plist" \
  -allowProvisioningUpdates \
  -authenticationKeyPath "$key" \
  -authenticationKeyID "$IOS_ASC_KEY_ID" \
  -authenticationKeyIssuerID "$IOS_ASC_ISSUER_ID"

ipas=("$out"/*.ipa)
[ "${#ipas[@]}" -eq 1 ] && [ -f "${ipas[0]}" ] || fail "the export did not write exactly one IPA"
run "Unpack the IPA" unzip -q "${ipas[0]}" -d "$work/ipa"
ipa_app="$work/ipa/Payload/poimen.app"

# The export signs with Apple's cloud-managed certificate. Its designated requirement names the
# certificate, and a letter with an accent in that name fails the check of App Store Connect (error
# 90035, #1366). So each bundle is signed again with the own certificate and a requirement on the team
# only. Inside out: the signature of a bundle seals the code in it.
# resign_bundle <name> <bundle> <profile>
resign_bundle() {
  local name="$1" bundle="$2" profile="$3" code
  [ -d "$bundle" ] || fail "the IPA has no $name"
  # The entitlements of the exported signature: the export filled in the team.
  codesign -d --entitlements - --xml "$bundle" > "$work/resign.entitlements" 2> /dev/null ||
    fail "$name in the IPA: the entitlements are not readable"
  cp -- "$profile" "$bundle/embedded.mobileprovision"
  if [ -d "$bundle/Frameworks" ]; then
    for code in "$bundle/Frameworks"/*; do
      [ -e "$code" ] || continue
      run "Re-sign ${code##*/} in $name" codesign --force --keychain "$IOS_RESIGN_KEYCHAIN" \
        --sign "$identity" -r "$work/requirement" "$code"
    done
  fi
  run "Re-sign $name" codesign --force --keychain "$IOS_RESIGN_KEYCHAIN" --sign "$identity" \
    --entitlements "$work/resign.entitlements" -r "$work/requirement" "$bundle"
}

if [ -n "$resign" ]; then
  # Lines like `  1) <SHA-1> "<name>"`. The name is never shown; the identity is named by its SHA-1.
  security find-identity -v -p codesigning "$IOS_RESIGN_KEYCHAIN" > "$work/identities" 2> /dev/null ||
    fail "the keychain IOS_RESIGN_KEYCHAIN is not readable"
  # Before the team id, which is part of the name.
  while IFS= read -r line; do
    secrets=("$line" "${secrets[@]}")
  done < <(sed -n 's/^ *[0-9][0-9]*) [0-9A-Fa-f]\{40\} "\(.*\)".*$/\1/p' "$work/identities")
  identity="$(sed -n 's/^ *[0-9][0-9]*) \([0-9A-Fa-f]\{40\}\) .*$/\1/p' "$work/identities")"
  identity="${identity%%[!0-9A-Fa-f]*}"
  [ -n "$identity" ] || fail "the keychain IOS_RESIGN_KEYCHAIN has no valid signing identity"
  echo "Re-sign with the identity $identity"
  printf 'designated => anchor apple generic and certificate leaf[subject.OU] = "%s" and %s\n' \
    "$APPLE_TEAM_ID" 'certificate 1[field.1.2.840.113635.100.6.2.1] /* exists */' > "$work/requirement"
  resign_bundle poimen.app "$ipa_app" "$IOS_PROFILE_APP"
  run "Pack the IPA" ditto -c -k -X --keepParent --sequesterRsrc "$work/ipa/Payload" "$work/resigned.ipa"
  mv -f -- "$work/resigned.ipa" "${ipas[0]}"
fi

# check <name> <bundle>: the bundle is signed for distribution;
# sets `version` and `build` of the bundle.
check() {
  local name="$1" bundle="$2"
  [ -d "$bundle" ] || fail "the IPA has no $name"
  # App Store Connect takes only an Apple Distribution certificate (error 90035); the cloud-managed
  # one Xcode uses is named "Apple Distribution" too. The other lines name paths, so a failure shows
  # only who signed, redacted.
  codesign -dvv "$bundle" > "$work/signature" 2>&1 || true
  if ! grep -q '^Authority=Apple Distribution' "$work/signature"; then
    grep -E '^(Authority|TeamIdentifier|Signature)=' "$work/signature" | redact >&2 || true
    fail "$name in the IPA is not signed for distribution"
  fi
  # App Store Connect reports a signature that fails its own requirement as 90035 too. One known cause:
  # a letter with an accent in the name of the certificate (#1366); the name itself is not shown.
  if ! codesign --verify --deep --strict --verbose=2 "$bundle" > "$work/verify" 2>&1; then
    redact < "$work/verify" >&2
    if grep '^Authority=Apple Distribution' "$work/signature" | LC_ALL=C grep -q '[^ -~]'; then
      echo "The name of the certificate has a character outside ASCII" >&2
    fi
    fail "$name in the IPA does not pass the check of its signature"
  fi
  version="$(plutil -extract CFBundleShortVersionString raw -o - "$bundle/Info.plist" 2> /dev/null)" ||
    fail "$name in the IPA has no CFBundleShortVersionString"
  build="$(plutil -extract CFBundleVersion raw -o - "$bundle/Info.plist" 2> /dev/null)" ||
    fail "$name in the IPA has no CFBundleVersion"
}

echo "Check the IPA"
check poimen.app "$ipa_app"
echo "Exported poimen $version ($build)"
