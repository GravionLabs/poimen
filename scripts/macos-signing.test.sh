#!/usr/bin/env bash
# Tests scripts/macos-signing.sh (plan, and sign-binaries with stub tools): run `bash scripts/macos-signing.test.sh`.
# shellcheck disable=SC2016
set -uo pipefail

script="$(cd "$(dirname "$0")" && pwd)/macos-signing.sh"
failures=0
check() { # <name> <condition...>
  local name=$1
  shift
  if "$@"; then echo "ok   $name"; else echo "FAIL $name"; failures=$((failures + 1)); fi
}
plan() { env -i PATH="$PATH" "$@" bash "$script" plan 2> /dev/null; }

cert=(APPLE_CERTIFICATE=x APPLE_CERTIFICATE_PASSWORD=p APPLE_SIGNING_IDENTITY="Developer ID Application: X (T)")
appleid=(APPLE_ID=a@b.c APPLE_PASSWORD=pw APPLE_TEAM_ID=T)
apikey=(APPLE_API_ISSUER=i APPLE_API_KEY=k APPLE_API_KEY_PATH=/tmp/k.p8)

check "no secrets: unsigned" test "$(plan)" = $'sign=false\nnotarize=false'
check "no secrets, required: fails" bash -c '! env -i PATH="$PATH" POIMEN_REQUIRE_SIGNING=true bash "$1" plan > /dev/null 2>&1' _ "$script"
check "certificate and Apple ID: signed and notarized" test "$(plan "${cert[@]}" "${appleid[@]}")" = $'sign=true\nnotarize=apple-id'
check "certificate and API key: signed and notarized" test "$(plan "${cert[@]}" "${apikey[@]}")" = $'sign=true\nnotarize=api-key'
check "API key wins over Apple ID" test "$(plan "${cert[@]}" "${apikey[@]}" "${appleid[@]}")" = $'sign=true\nnotarize=api-key'
check "certificate only: signed, not notarized" test "$(plan "${cert[@]}")" = $'sign=true\nnotarize=false'
check "certificate only, required: fails" bash -c '! env -i PATH="$PATH" POIMEN_REQUIRE_SIGNING=true APPLE_CERTIFICATE=x APPLE_CERTIFICATE_PASSWORD=p APPLE_SIGNING_IDENTITY=i bash "$1" plan > /dev/null 2>&1' _ "$script"
check "complete, required: passes" test "$(plan POIMEN_REQUIRE_SIGNING=true "${cert[@]}" "${appleid[@]}")" = $'sign=true\nnotarize=apple-id'
check "missing password: unsigned" test "$(plan APPLE_CERTIFICATE=x APPLE_SIGNING_IDENTITY=i "${appleid[@]}")" = $'sign=false\nnotarize=false'
check "partial Apple ID: not notarized" test "$(plan "${cert[@]}" APPLE_ID=a APPLE_PASSWORD=p)" = $'sign=true\nnotarize=false'
check "unknown command: exit 2" bash -c 'bash "$1" nope 2> /dev/null; test $? = 2' _ "$script"
check "verify rejects a missing app" bash -c '! bash "$1" verify /nonexistent.app 2> /dev/null' _ "$script"

# sign-binaries: stubs of the macOS tools log their calls and never sign or send anything.
tmp=$(mktemp -d)
trap 'rm -rf "${tmp:?}"' EXIT
mkdir "$tmp/stubs"
cat > "$tmp/stubs/codesign" <<'STUB'
#!/usr/bin/env bash
echo "codesign $*" >> "$CALLS"
case "$1" in
  -dv) echo "CodeDirectory v=20500 flags=${STUB_FLAGS:-0x10000(runtime)}" >&2 ;;
  --verify) [[ "$*" != *"${STUB_BAD_SIGNATURE:-none}" ]] ;;
  --force) [[ "$*" != *"${STUB_SIGN_FAILS:-none}" ]] ;;
esac
STUB
cat > "$tmp/stubs/security" <<'STUB'
#!/usr/bin/env bash
echo "security $*" >> "$CALLS"
[[ "$*" != "list-keychains -d user" ]] || echo '    "/Users/me/Library/Keychains/login.keychain-db"'
[[ "$1" != import ]] || { echo "cert $(cat "$2")" >> "$CALLS"; [[ -z "${STUB_IMPORT_FAILS:-}" ]]; }
STUB
cat > "$tmp/stubs/zip" <<'STUB'
#!/usr/bin/env bash
echo "zip $*" >> "$CALLS"
STUB
cat > "$tmp/stubs/xcrun" <<'STUB'
#!/usr/bin/env bash
echo "xcrun $*" >> "$CALLS"
[[ "$2" != submit ]] || printf '{"id":"sub-1","status":"%s"}\n' "${STUB_STATUS:-Accepted}"
exit "${STUB_XCRUN_EXIT:-0}"
STUB
chmod +x "$tmp"/stubs/*

# Runs sign-binaries on a new directory with two binaries and a subdirectory; sets `code` and `dir`.
sign_binaries() { # <VAR=value...>
  dir=$(mktemp -d "$tmp/run.XXXXXX")
  mkdir -p "$dir/bin/sub" "$dir/scratch"
  echo a > "$dir/bin/poimen-pty-host"
  echo b > "$dir/bin/poimen-server"
  : > "$dir/calls.log"
  env -i PATH="$tmp/stubs:$PATH" TMPDIR="$dir/scratch" CALLS="$dir/calls.log" "$@" \
    bash "$script" sign-binaries "$dir/bin" > "$dir/out.log" 2>&1
  code=$?
}
called() { grep -Eq -- "$1" "$dir/calls.log"; }
not_called() { ! called "$1"; }
logged() { grep -q -- "$1" "$dir/out.log"; }
no_calls() { test ! -s "$dir/calls.log"; }
count() { grep -Ec -- "$1" "$dir/calls.log"; }
line() { grep -En -- "$1" "$dir/calls.log" | tail -1 | cut -d: -f1; }
deletes_keychain() { called "^security delete-keychain .*sign.keychain-db$"; }
# macOS mktemp ignores TMPDIR without -t, so the keychain's directory is read from the calls.
no_files_left() {
  local keychain
  keychain=$(sed -n 's/^security delete-keychain //p' "$dir/calls.log")
  test -n "$keychain" && test ! -e "$(dirname "$keychain")"
}
bincert=(APPLE_CERTIFICATE="$(printf p12 | base64)" APPLE_CERTIFICATE_PASSWORD=p APPLE_SIGNING_IDENTITY="Developer ID Application: X (T)")

sign_binaries
check "sign-binaries, no secrets: passes" test "$code" = 0
check "sign-binaries, no secrets: warns" logged "::warning::macOS binaries will be UNSIGNED"
check "sign-binaries, no secrets: runs no tool" no_calls

sign_binaries POIMEN_REQUIRE_SIGNING=true
check "sign-binaries, no secrets, required: fails" test "$code" != 0
check "sign-binaries, no secrets, required: names the reason" logged "::error::macOS signing is required"
check "sign-binaries, no secrets, required: runs no tool" no_calls

sign_binaries "${bincert[@]}"
check "sign-binaries, certificate only: passes" test "$code" = 0
check "sign-binaries, certificate only: warns" logged "::warning::macOS binaries will be signed but NOT notarized"
check "sign-binaries, certificate only: signs both" test "$(count '^codesign --force')" = 2
check "sign-binaries, certificate only: sends nothing" not_called "^xcrun"

sign_binaries "${bincert[@]}" POIMEN_REQUIRE_SIGNING=true
check "sign-binaries, certificate only, required: fails" test "$code" != 0
check "sign-binaries, certificate only, required: signs nothing" no_calls

sign_binaries POIMEN_REQUIRE_SIGNING=true "${bincert[@]}" "${apikey[@]}"
check "sign-binaries, API key: passes" test "$code" = 0
check "sign-binaries imports the decoded certificate" called "^cert p12$"
check "sign-binaries keeps the keychains of the search list" called "list-keychains -d user -s .*sign.keychain-db /Users/me/Library/Keychains/login.keychain-db$"
for name in poimen-pty-host poimen-server; do
  check "sign-binaries signs $name with the hardened runtime" called "^codesign --force --options runtime --timestamp .*--sign Developer ID Application: X \(T\) .*/bin/$name$"
  check "sign-binaries verifies $name" called "^codesign --verify --strict .*/bin/$name$"
done
check "sign-binaries leaves a subdirectory alone" not_called "/bin/sub"
check "sign-binaries zips both" called "^zip .*/bin/poimen-pty-host .*/bin/poimen-server$"
check "sign-binaries signs before it zips" test "$(line '^codesign --force')" -lt "$(line '^zip')"
check "sign-binaries notarizes the zip with the API key" called "^xcrun notarytool submit .*binaries.zip --key /tmp/k.p8 --key-id k --issuer i --wait"
check "sign-binaries deletes its keychain" deletes_keychain
check "sign-binaries leaves no file behind" no_files_left

check "sign-binaries gives no entitlements to other binaries" not_called "entitlements"

# srt (ADR 0044) is compiled JavaScript: under the hardened runtime it needs the JIT entitlements.
dir=$(mktemp -d "$tmp/srt.XXXXXX")
mkdir -p "$dir/bin" "$dir/scratch"
touch "$dir/bin/srt-rc"
: > "$dir/calls.log"
env -i PATH="$tmp/stubs:$PATH" TMPDIR="$dir/scratch" CALLS="$dir/calls.log" "${bincert[@]}" "${apikey[@]}" \
  bash "$script" sign-binaries "$dir/bin" > "$dir/out.log" 2>&1
check "sign-binaries signs srt with the entitlements" called "^codesign --force .*--entitlements .*src-tauri/entitlements.plist .*/srt-rc$"

dir=$(mktemp -d "$tmp/file.XXXXXX")
mkdir "$dir/scratch"
touch "$dir/srt-aarch64-apple-darwin"
: > "$dir/calls.log"
env -i PATH="$tmp/stubs:$PATH" TMPDIR="$dir/scratch" CALLS="$dir/calls.log" "${bincert[@]}" "${apikey[@]}" \
  bash "$script" sign-file "$dir/srt-aarch64-apple-darwin" > "$dir/out.log" 2>&1
code=$?
check "sign-file: passes" test "$code" = 0
check "sign-file signs the srt sidecar with the entitlements" called "^codesign --force .*--entitlements .*src-tauri/entitlements.plist .*/srt-aarch64-apple-darwin$"
check "sign-file verifies it" called "^codesign --verify --strict .*/srt-aarch64-apple-darwin$"
check "sign-file does not notarize" not_called "^xcrun"
check "sign-file leaves no file behind" no_files_left
check "sign-file without the certificate: fails" bash -c '! env -i PATH="$PATH" bash "$1" sign-file "$1" 2> /dev/null' _ "$script"

sign_binaries "${bincert[@]}" "${appleid[@]}"
check "sign-binaries, Apple ID: passes" test "$code" = 0
check "sign-binaries notarizes with the Apple ID" called "^xcrun notarytool submit .*--apple-id a@b.c --password pw --team-id T --wait"

sign_binaries "${bincert[@]}" "${apikey[@]}" STUB_STATUS=Invalid
check "sign-binaries, rejected with exit 0: fails" test "$code" != 0
check "sign-binaries, rejected: fetches the log" called "^xcrun notarytool log sub-1 "
check "sign-binaries, rejected: leaves no file behind" no_files_left

sign_binaries "${bincert[@]}" "${apikey[@]}" STUB_XCRUN_EXIT=1
check "sign-binaries, notarytool fails: fails" test "$code" != 0

# A failure before the notarization fails and sends nothing.
for broken in STUB_IMPORT_FAILS=1 STUB_SIGN_FAILS=/poimen-pty-host STUB_BAD_SIGNATURE=/poimen-pty-host "STUB_FLAGS=0x0(none)"; do
  sign_binaries "${bincert[@]}" "${apikey[@]}" "$broken"
  check "sign-binaries, $broken: fails" test "$code" != 0
  check "sign-binaries, $broken: sends nothing" not_called "^xcrun"
  check "sign-binaries, $broken: leaves no file behind" no_files_left
done

mkdir "$tmp/empty"
check "sign-binaries rejects a missing directory" bash -c '! bash "$1" sign-binaries /nonexistent 2> /dev/null' _ "$script"
check "sign-binaries rejects an empty directory" bash -c '! bash "$1" sign-binaries "$2" 2> /dev/null' _ "$script" "$tmp/empty"

((failures == 0)) || { echo "$failures failed"; exit 1; }
echo "all passed"
