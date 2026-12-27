#!/usr/bin/env bash
# Runs a command and runs it again when it failed on a refused download, as Maven Central answers with 429:
# `bash scripts/retry-download.sh <command> [args...]`. At most two more tries, 60 seconds apart. Any other failure
# ends at once. The exit code is the one of the last try.
set -uo pipefail

if [ "$#" -eq 0 ]; then
  echo "usage: retry-download.sh <command> [args...]" >&2
  exit 2
fi

reasons=("Received status code 429" "Could not GET" "Could not resolve all artifacts")
tries=3
wait_seconds=60

log=$(mktemp) || exit 1
trap 'rm -f "$log"' EXIT

for ((try = 1; ; try++)); do
  code=0
  "$@" 2>&1 | tee "$log" || code=${PIPESTATUS[0]}
  if [ "$code" -eq 0 ] || [ "$try" -ge "$tries" ]; then exit "$code"; fi
  reason=
  for text in "${reasons[@]}"; do
    if grep -qF -- "$text" "$log"; then
      reason=$text
      break
    fi
  done
  if [ -z "$reason" ]; then exit "$code"; fi
  echo "retry-download: exit code $code and \"$reason\" in the output, try $((try + 1)) of $tries in $wait_seconds s"
  sleep "$wait_seconds"
done
