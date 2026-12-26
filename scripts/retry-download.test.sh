#!/usr/bin/env bash
# Tests scripts/retry-download.sh: run `bash scripts/retry-download.test.sh`. Needs no network and does not wait.
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/retry-download.sh"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
failures=0

check() { # <name> <condition...>
  local name=$1
  shift
  if "$@"; then echo "ok   $name"; else echo "FAIL $name"; failures=$((failures + 1)); fi
}

mkdir "$tmp/bin"
# `sleep` only notes how long it was asked to wait.
cat > "$tmp/bin/sleep" <<'FAKE'
#!/bin/sh
echo "$1" >> "$FAKE_DIR/sleeps"
FAKE
# The command: its n-th call prints line n of $FAKE_DIR/plan (`<exit code> <text>`) to stderr and exits with the code.
cat > "$tmp/bin/fake" <<'FAKE'
#!/bin/sh
echo "$*" >> "$FAKE_DIR/calls"
line=$(sed -n "$(wc -l < "$FAKE_DIR/calls" | tr -d ' ')p" "$FAKE_DIR/plan")
echo "${line#* }" >&2
exit "${line%% *}"
FAKE
chmod +x "$tmp/bin/sleep" "$tmp/bin/fake"

run() { # <plan line...>; sets $code, $calls, $sleeps and $tries (the announced further tries)
  rm -f "$tmp/calls" "$tmp/sleeps"
  : > "$tmp/calls"
  : > "$tmp/sleeps"
  printf '%s\n' "$@" > "$tmp/plan"
  code=0
  FAKE_DIR="$tmp" PATH="$tmp/bin:$PATH" bash "$script" fake "one two" three > "$tmp/log" 2>&1 || code=$?
  calls=$(wc -l < "$tmp/calls" | tr -d ' ')
  sleeps=$(tr '\n' ' ' < "$tmp/sleeps")
  tries=$(grep -c '^retry-download:' "$tmp/log" || true)
}

too_many="> Could not GET 'https://repo.maven.apache.org/a.pom'. Received status code 429 from server: Too Many Requests"

run "0 built"
check "success: exit 0" test "$code" -eq 0
check "success: run once" test "$calls" -eq 1
check "success: no wait" test -z "$sleeps"
check "success: the output is shown" grep -qx "built" "$tmp/log"
check "the arguments reach the command unchanged" grep -qx "one two three" "$tmp/calls"

run "1 $too_many" "0 built"
check "429 then success: exit 0" test "$code" -eq 0
check "429 then success: run twice" test "$calls" -eq 2
check "429 then success: waits 60 seconds" test "$sleeps" = "60 "
check "429 then success: both outputs are shown" test "$(grep -c -e 'status code 429 from' -e '^built$' "$tmp/log")" -eq 2
check "429 then success: one line announces the try" test "$tries" -eq 1
check "429 then success: the line names the reason" grep -q '^retry-download: .*"Received status code 429".*try 2 of 3' "$tmp/log"

for text in "Received status code 429" "Could not GET" "Could not resolve all artifacts"; do
  run "1 $text" "0 built"
  check "\"$text\" alone is run again" test "$calls" -eq 2
  check "\"$text\" alone is the announced reason" grep -qF "\"$text\" in the output" "$tmp/log"
done

run "3 $too_many" "4 $too_many" "5 $too_many" "0 built"
check "three failed downloads: the exit code of the last try" test "$code" -eq 5
check "three failed downloads: run three times" test "$calls" -eq 3
check "three failed downloads: two waits" test "$sleeps" = "60 60 "
check "three failed downloads: two announced tries" test "$tries" -eq 2

run "7 e: Unresolved reference" "0 built"
check "another failure: its exit code" test "$code" -eq 7
check "another failure: run once" test "$calls" -eq 1
check "another failure: no wait, no announced try" test -z "$sleeps" -a "$tries" -eq 0

run "1 $too_many" "9 e: Unresolved reference" "0 built"
check "another failure after a 429: ends with it" test "$code" -eq 9 -a "$calls" -eq 2

code=0
bash "$script" > /dev/null 2>&1 || code=$?
check "no command: exit 2" test "$code" -eq 2

if [ "$failures" -ne 0 ]; then echo "$failures failed"; exit 1; fi
echo "all passed"
