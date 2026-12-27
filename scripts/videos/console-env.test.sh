#!/usr/bin/env bash
# Tests scripts/videos/console-env.sh: run `bash scripts/videos/console-env.test.sh`.
# Needs poimen-server, poimen-pty-host and poimen on PATH (release or debug; CI takes the debug build). It starts its own
# server on a temporary socket and never connects to the user's.
# The checks pass their values as positional arguments to bash -c, so the single quotes are intended.
# shellcheck disable=SC2016
set -euo pipefail

# Run inside a poimen terminal, these name the user's server: the checks set their own.
unset POIMEN_SOCKET POIMEN_STATE_DIR POIMEN_TERMINAL_ID
script="$(cd "$(dirname "$0")" && pwd)/console-env.sh"
for tool in poimen-server poimen-pty-host poimen; do
  command -v "$tool" > /dev/null || { echo "console-env.test.sh: $tool is not on PATH" >&2; exit 1; }
done

# A short path: a Unix socket path has a limit of about 100 bytes.
work=$(mktemp -d "${TMPDIR:-/tmp}/poimen-env-test.XXXXXX")
socket=$work/run/server.sock
state=$work/state
env_script() { POIMEN_SOCKET=$socket POIMEN_STATE_DIR=$state bash "$script" "$@"; }
# Also when a check fails: the server and its terminals end with the test.
trap 'env_script stop > /dev/null 2>&1 || true; rm -rf "$work"' EXIT
failures=0

check() { # <name> <condition...>
  local name=$1
  shift
  if "$@"; then echo "ok   $name"; else echo "FAIL $name"; failures=$((failures + 1)); fi
}

ls_json() { POIMEN_SOCKET=$socket HOME=$state/home poimen ls --json; }
# The demo agents' processes: their command line names the go file of the state dir.
agents() { pgrep -f "demo-agent.sh $state/go" | wc -l; }
# The PTY hosts of the server that still run, by the pid each writes into the log next to its endpoint.
hosts() {
  sed -n 's/.*poimen-pty-host started .* pid \([0-9]*\) child pid.*/\1/p' "$work"/run/hosts/*.log 2> /dev/null |
    while read -r pid; do ps -o comm= -p "$pid" || true; done | grep -c '^poimen-pty-host' || true
}

check "refuses without POIMEN_SOCKET" bash -c \
  '! POIMEN_STATE_DIR=$2 bash "$1" start 2> /dev/null && [[ ! -e $2 ]]' _ "$script" "$state"
check "names POIMEN_SOCKET when it refuses" bash -c \
  'POIMEN_STATE_DIR=$2 bash "$1" start 2>&1 | grep -q "POIMEN_SOCKET is unset"' _ "$script" "$state"
check "refuses without POIMEN_STATE_DIR" bash -c \
  '! POIMEN_SOCKET=$2 bash "$1" start 2> /dev/null && [[ ! -e $2 ]]' _ "$script" "$socket"
check "refuses the default socket" bash -c \
  '! XDG_RUNTIME_DIR=$3 POIMEN_SOCKET=$3/poimen/server.sock POIMEN_STATE_DIR=$2 bash "$1" start 2> /dev/null' \
  _ "$script" "$state" "$work/xdg"
check "the tui refuses without POIMEN_SOCKET" bash -c \
  '! POIMEN_STATE_DIR=$2 bash "$1" tui 2> /dev/null' _ "$script" "$state"

env_script start > /dev/null
pid=$(< "$state/server.pid")
check "the server runs" kill -0 "$pid"
check "it listens on the temporary socket" test -S "$socket"
listing=$(ls_json)
check "it has the space demo-api" grep -q '"name":"demo-api"' <<< "$listing"
check "the space has the terminals api, docs and tests" bash -c \
  'for n in api docs tests; do grep -q "\"name\":\"$n\",\"program\"" <<< "$1" || exit 1; done' _ "$listing"
check "the three agents report idle through OSC 7501 before the go" \
  test "$(grep -o '"agent":{"agent":"demo","reported_at":[0-9]*,"status":"idle"' <<< "$listing" | wc -l)" -eq 3
check "the demo agents run" test "$(agents)" -eq 3
check "each terminal has its PTY host" test "$(hosts)" -eq 3
check "the user config stays in the private HOME" test -f "$state/home/.config/poimen/config.json"
check "a second start refuses the socket in use" bash -c \
  '! POIMEN_SOCKET=$2 POIMEN_STATE_DIR=$3 bash "$1" start 2> /dev/null' _ "$script" "$socket" "$state"

env_script stop
check "stop ends the server" bash -c '! kill -0 "$1" 2> /dev/null' _ "$pid"
check "stop removes the socket" test ! -e "$socket"
check "stop ends the PTY hosts" test "$(hosts)" -eq 0
check "stop ends the demo agents" test "$(agents)" -eq 0
check "stop forgets the pid" test ! -e "$state/server.pid"
check "a second stop does nothing" env_script stop

rm -rf "$state" "$work/run"
# The command records the pid of the server it ran beside.
check "run passes the exit code of its command" bash -c \
  'POIMEN_SOCKET=$2 POIMEN_STATE_DIR=$3 bash "$1" run -- bash -c "cp \"\$POIMEN_STATE_DIR/server.pid\" \"$4\"; exit 7" > /dev/null
  test $? -eq 7' _ "$script" "$socket" "$state" "$work/run-pid"
check "run stops the server after its command" bash -c \
  'test -s "$1" && ! kill -0 "$(< "$1")" 2> /dev/null && [[ ! -e $2 ]]' _ "$work/run-pid" "$socket"
check "run ends the PTY hosts, also right after the start" test "$(hosts)" -eq 0

if ((failures)); then
  echo "$failures check(s) failed"
  exit 1
fi
echo "all checks passed"
