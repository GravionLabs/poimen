#!/usr/bin/env bash
# The PTY flood measurement of #1615 (docs/agents/backend-and-server.md, "PTY byte path: measurement").
# Starts a separate poimen-server with its own socket, state and home directories (never the installed server),
# floods one terminal with a file through `cat`, and runs scripts/pty-flood-bench.mjs over the Unix socket RUNS
# times and once through `poimen-server stdio`. With PROFILE_BIN set, a second server runs that (unstripped) build
# under `perf record` for one flood, and the symbols of the server and of its poimen-pty-host are summarized.
#
# Usage: scripts/pty-flood-bench.sh [server-binary]
#   server-binary  the poimen-server to measure (default: the release build of this checkout)
#   PROFILE_BIN    an unstripped build of the same version, for the profile (optional)
#   SIZE_MIB       size of the flooded file (default 100)
#   RUNS           timed runs over the Unix socket (default 3)
set -euo pipefail

here="$(cd "$(dirname "$0")/.." && pwd)"
target="$(cd "$here/src-tauri" && cargo metadata --format-version 1 --no-deps 2>/dev/null | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>process.stdout.write(JSON.parse(s).target_directory))')"
server_bin="${1:-$target/release/poimen-server}"
size_mib="${SIZE_MIB:-100}"
runs="${RUNS:-3}"

work="$(mktemp -d "${TMPDIR:-/tmp}/poimen-flood.XXXXXX")"
mkdir -m 700 "$work/run" "$work/home" "$work/state"
echo "work directory: $work"
echo "machine: $(nproc) CPUs, load $(cut -d' ' -f1-3 /proc/loadavg) at start"
"$server_bin" --version

# `yes` ends by SIGPIPE when head has its bytes; that status is expected under pipefail.
yes "poimen flood 1615 the quick brown fox jumps over the lazy dog 0123456789 abcdefghijklmnopqrstuvwxyz" \
  | head -c "$((size_mib * 1048576))" > "$work/flood.txt" || true

# Starts the bench server from $1 on the socket of this work directory; sets server_pid.
start_server() {
  rm -f "$work/run/server.sock"
  env POIMEN_SOCKET="$work/run/server.sock" POIMEN_STATE_DIR="$work/state" HOME="$work/home" \
    "$1" > "$work/server.out" 2>&1 &
  server_pid=$!
  for _ in $(seq 100); do [ -S "$work/run/server.sock" ] && break; sleep 0.1; done
  [ -S "$work/run/server.sock" ] || { echo "server did not start: $(cat "$work/server.out")"; exit 1; }
}

# Ends the bench server's terminals and the server (only this work directory's socket is touched).
stop_server() {
  node -e '
const net = require("node:net");
const c = net.createConnection(process.argv[1]);
c.on("connect", () => c.write(JSON.stringify({ id: "1", method: "server.shutdown", params: {} }) + "\n"));
c.on("data", () => c.destroy());
c.on("error", () => {});
' "$work/run/server.sock"
  wait "$server_pid" 2>/dev/null || true
}

start_server "$server_bin"
bench=(node "$here/scripts/pty-flood-bench.mjs" --socket "$work/run/server.sock" --file "$work/flood.txt" --server-pid "$server_pid")

for i in $(seq "$runs"); do
  echo "run $i:"
  "${bench[@]}" --out "$work/run-$i.json"
done

echo "stdio bridge:"
"${bench[@]}" --stdio "$server_bin" --out "$work/run-stdio.json"
stop_server

if [ -n "${PROFILE_BIN:-}" ]; then
  start_server "$PROFILE_BIN"
  bench=(node "$here/scripts/pty-flood-bench.mjs" --socket "$work/run/server.sock" --file "$work/flood.txt" --server-pid "$server_pid")
  echo "profile:"
  perf record -F 499 -g -p "$server_pid" -o "$work/perf.data" > "$work/perf.log" 2>&1 &
  perf_pid=$!
  sleep 1
  "${bench[@]}" --out "$work/run-profile.json"
  kill -INT "$perf_pid"; wait "$perf_pid" 2>/dev/null || true
  perf report -i "$work/perf.data" --no-children --sort comm,sym --stdio 2>/dev/null | grep -v '^#' | grep -v '^$' | head -120 > "$work/perf-report.txt"
  echo "perf report: $work/perf-report.txt"
  stop_server
fi

node -e 'process.stdout.write(JSON.stringify(process.argv.slice(1).map((f) => JSON.parse(require("fs").readFileSync(f, "utf8"))), null, 1))' \
  "$work"/run-*.json > "$work/summary.json"
echo "summary: $work/summary.json"
echo "machine: load $(cut -d' ' -f1-3 /proc/loadavg) at end"
