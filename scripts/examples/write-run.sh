#!/bin/sh
# Example writer of agent-events for poimen's Runs view (site/guide/runs.md, "Report your own runs").
# It writes one run of one task to <run>.jsonl in the event directory: run.started, task.started,
# task.finished and run.finished, one JSON object of version 1 per line.
#
# Usage: scripts/examples/write-run.sh <run-id>
#   The directory is AGENT_EVENTS_DIR when set, else $XDG_STATE_HOME/agent-events
#   (~/.local/state/agent-events). In a poimen terminal POIMEN_TERMINAL_ID links the run to its pane.
# The run id must be plain text without quotes or backslashes, and the run must be new.
set -eu

run="${1:?usage: write-run.sh <run-id>}"
dir="${AGENT_EVENTS_DIR:-${XDG_STATE_HOME:-$HOME/.local/state}/agent-events}"
file="$dir/$run.jsonl"
mkdir -p "$dir"
if [ -e "$file" ]; then
  echo "write-run.sh: $file exists; choose a new run id" >&2
  exit 1
fi

host=""
if [ -n "${POIMEN_TERMINAL_ID:-}" ]; then
  host=",\"host\":{\"poimen.terminal\":\"$POIMEN_TERMINAL_ID\"}"
fi

seq=0
emit() {
  seq=$((seq + 1))
  printf '{"v":1,"seq":%d,"ts":"%s","run":"%s",%s}\n' \
    "$seq" "$(date -u +%Y-%m-%dT%H:%M:%S.000Z)" "$run" "$1" >> "$file"
}

emit "\"type\":\"run.started\",\"tone\":\"neutral\"$host"
emit '"type":"task.started","tone":"neutral","task":"example-1","subject":{"kind":"example.item","id":"1","title":"Example task"}'
emit '"type":"task.finished","tone":"success","task":"example-1","outcome":"succeeded"'
emit '"type":"run.finished","tone":"success","outcome":"succeeded"'

echo "$file"
