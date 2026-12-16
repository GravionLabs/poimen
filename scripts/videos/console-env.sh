#!/usr/bin/env bash
# A throwaway poimen-server for the console video (site/tapes/console.tape), never the user's.
#
#   console-env.sh start           starts poimen-server from PATH and creates the space "demo-api"
#                                  with three terminals running demo-agent.sh
#   console-env.sh tui             starts the demo agents' schedule and runs the poimen TUI
#   console-env.sh stop            shuts the server down with its terminals
#   console-env.sh run -- <cmd..>  start, run <cmd..>, stop (also when it fails); exits with its code
#
# POIMEN_SOCKET and POIMEN_STATE_DIR must name a temporary socket and state dir: the script refuses
# to run without them and on the default socket, and `start` refuses a socket a server answers on.
# The server and the TUI get a HOME of their own below POIMEN_STATE_DIR, so the user's config
# (layouts, trusted projects, harnesses) is neither read nor written.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
space_name=demo-api

fail() {
  echo "console-env: $*" >&2
  exit 1
}

if [[ -z ${POIMEN_SOCKET:-} ]]; then
  fail "POIMEN_SOCKET is unset; set it to a socket in a temporary directory (the default socket is the user's server)"
fi
if [[ -z ${POIMEN_STATE_DIR:-} ]]; then
  fail "POIMEN_STATE_DIR is unset; set it to a temporary directory"
fi
for default in "${XDG_RUNTIME_DIR:-}/poimen/server.sock" "${XDG_RUNTIME_DIR:-}/poimen-rc/server.sock" \
  "${TMPDIR:-/tmp}/poimen-$(id -un)/server.sock" "${TMPDIR:-/tmp}/poimen-rc-$(id -un)/server.sock"; do
  [[ $POIMEN_SOCKET == "$default" ]] && fail "POIMEN_SOCKET is the default socket $default"
done
# Neither the console nor the server may take a terminal id of another server for its own.
unset POIMEN_TERMINAL_ID

state=$POIMEN_STATE_DIR
home=$state/home
# Below the private HOME, so the TUI shows it as ~/src/demo-api.
project=$home/src/$space_name
pid_file=$state/server.pid
hosts=$(dirname "$POIMEN_SOCKET")/hosts
go_file=$state/go

# The private HOME and XDG directories of the server, the TUI and the CLI calls.
home_env=(env HOME="$home" XDG_CONFIG_HOME="$home/.config" XDG_STATE_HOME="$home/.local/state"
  XDG_CACHE_HOME="$home/.cache" SHELL=/bin/bash)
with_home() { "${home_env[@]}" "$@"; }

server_pid() {
  [[ -f $pid_file ]] || return 1
  local pid
  pid=$(< "$pid_file")
  kill -0 "$pid" 2> /dev/null && echo "$pid"
}

# wait_for <seconds> <cmd..>: retries the command every 0.1 s until it succeeds or the time is up.
wait_for() {
  local tries=$(($1 * 10))
  shift
  until "$@" > /dev/null 2>&1; do
    tries=$((tries - 1))
    ((tries > 0)) || return 1
    sleep 0.1
  done
}

json_string() { # quotes the text as a JSON string
  local s=${1//\\/\\\\}
  printf '"%s"' "${s//\"/\\\"}"
}

agent_command() { # the line the layout pane types into its shell
  printf 'exec bash %q %q %q' "$here/demo-agent.sh" "$go_file" "$1"
}

start() {
  for tool in poimen-server poimen-pty-host poimen; do
    command -v "$tool" > /dev/null || fail "$tool is not on PATH (the release tarball poimen-server-<version>-<target>.tar.gz holds all three)"
  done
  [[ -e $POIMEN_SOCKET ]] && fail "something is at $POIMEN_SOCKET already; use a fresh temporary socket"
  server_pid > /dev/null && fail "the server of $state runs already"

  local socket_dir
  socket_dir=$(dirname "$POIMEN_SOCKET")
  mkdir -p "$socket_dir" "$home" "$project/.poimen"
  chmod 700 "$socket_dir"
  rm -f "$go_file"
  cat > "$project/.poimen/config.json" << EOF
{
  "layout": {
    "panes": [
      { "name": "api", "command": $(json_string "$(agent_command api)") },
      { "name": "docs", "command": $(json_string "$(agent_command docs)"), "split": { "from": "api", "direction": "right", "ratio": 0.5 } },
      { "name": "tests", "command": $(json_string "$(agent_command tests)"), "split": { "from": "docs", "direction": "down" } }
    ]
  }
}
EOF

  # env execs the server, so $! is its pid.
  (cd "$state" && exec "${home_env[@]}" nohup poimen-server > "$state/server.log" 2>&1 &
    echo $! > "$pid_file")
  if ! wait_for 10 with_home poimen ls; then
    stop
    fail "poimen-server did not answer on $POIMEN_SOCKET within 10 s (log: $state/server.log)"
  fi
  # The project file lists the commands, so it needs trust; it is our own file in our own HOME.
  with_home poimen space new "$project" --name "$space_name" --trust > /dev/null
  # Each pane reports idle once demo-agent.sh runs in it.
  if ! wait_for 10 agents_reported 3; then
    stop
    fail "the demo agents did not report within 10 s"
  fi
  echo "console-env: poimen-server runs on $POIMEN_SOCKET with the space $space_name"
}

agents_reported() { # succeeds when <n> terminals have a status from OSC 7501
  [[ $(with_home poimen ls --json | grep -o '"agent_source": *"osc7501"' | wc -l) -ge $1 ]]
}

tui() {
  server_pid > /dev/null || fail "no server of $state runs; run console-env.sh start first"
  touch "$go_file"
  exec "${home_env[@]}" poimen
}

stop() {
  local pid
  if pid=$(server_pid); then
    # server.shutdown ends every terminal (and its poimen-pty-host) before the server exits. The
    # bridge would start a server when none answers, so it runs only while ours does.
    printf '{"id":"1","method":"server.shutdown"}\n' | with_home poimen-server stdio > /dev/null 2>&1 || true
    if ! wait_for 10 gone "$pid"; then
      kill -TERM "$pid" 2> /dev/null || true
      echo "console-env: the server did not shut down in time and was killed" >&2
    fi
    # Each poimen-pty-host ends once its child ended. A shutdown right after the space was created
    # can leave a host waiting for its orphan timeout: end it by the pid in its log.
    if ! wait_for 5 hosts_ended; then
      end_hosts
      wait_for 5 hosts_ended || echo "console-env: a PTY host still runs in $hosts" >&2
    fi
  fi
  rm -f "$pid_file" "$go_file"
}

gone() { ! kill -0 "$1" 2> /dev/null; }

# The pids of this server's poimen-pty-host processes that still run, from the logs next to their
# endpoints (a host writes its pid there when it starts).
host_pids() {
  local log pid
  for log in "$hosts"/*.log; do
    [[ -f $log ]] || continue
    pid=$(sed -n 's/.*poimen-pty-host started .* pid \([0-9]*\) child pid.*/\1/p' "$log" | tail -n 1)
    [[ -n $pid && $(ps -o comm= -p "$pid" 2> /dev/null) == poimen-pty-host* ]] && echo "$pid"
  done
  return 0
}

hosts_ended() { [[ -z $(host_pids) ]]; }

end_hosts() {
  local pid
  for pid in $(host_pids); do kill -TERM "$pid" 2> /dev/null || true; done
}

case ${1:-} in
  start) start ;;
  tui) tui ;;
  stop) stop ;;
  run)
    shift
    [[ ${1:-} == -- ]] && shift
    [[ $# -gt 0 ]] || fail "usage: console-env.sh run -- <cmd..>"
    trap stop EXIT
    start
    "$@"
    ;;
  *)
    echo "usage: console-env.sh start|tui|stop|run -- <cmd..>" >&2
    exit 2
    ;;
esac
