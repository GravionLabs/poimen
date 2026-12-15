#!/usr/bin/env bash
# A stand-in agent for the console video: prints agent-like output and reports its status through
# OSC 7501 (docs/protocol.md, "Agent status") on a fixed schedule. No account, no network.
#
#   demo-agent.sh <go-file> api|docs|tests
#
# It reports idle until <go-file> exists (console-env.sh tui creates it when the TUI starts), so the
# schedule begins with the recording. The api agent asks a permission and goes on after an answer
# line or after a timeout, whichever comes first. The process stays after done, so the terminal stays.
set -euo pipefail

usage() {
  echo "usage: demo-agent.sh <go-file> api|docs|tests" >&2
  exit 2
}
[[ $# -eq 2 ]] || usage
go_file=$1
profile=$2
case $profile in api | docs | tests) ;; *) usage ;; esac

st=$'\033\\' # the string terminator ESC \

b64() { printf '%s' "$1" | base64 | tr -d '\n'; }

# report <state> [<message>] [<extra key=value>]: one OSC 7501 report, ended by ST.
report() {
  local fields="state=$1:app=demo"
  [[ -n ${2:-} ]] && fields+=":msg=$(b64 "$2")"
  [[ -n ${3:-} ]] && fields+=":$3"
  printf '\033]7501;%s%s' "$fields" "$st"
}

# say <seconds> <line>: waits, then prints the line, as an agent streams its work.
say() {
  sleep "$1"
  printf '%b\n' "$2"
}

dim=$'\033[2m' bold=$'\033[1m' green=$'\033[32m' yellow=$'\033[33m' cyan=$'\033[36m' off=$'\033[0m'

# Clear the screen and the scrollback, so the command line the layout typed is not shown.
printf '\033[H\033[2J\033[3J'
report idle
while [[ ! -e $go_file ]]; do sleep 0.1; done

case $profile in
  api)
    report working
    say 0 "${bold}> Add a rate limit per account to the API${off}"
    say 0.8 "${cyan}●${off} Read src/limits/account.rs ${dim}(142 lines)${off}"
    say 0.7 "${cyan}●${off} Read src/routes/mod.rs ${dim}(88 lines)${off}"
    say 0.9 "${cyan}●${off} Edit src/limits/account.rs ${green}+18${off} ${dim}-4${off}"
    say 0.8 "${cyan}●${off} Edit src/routes/mod.rs ${green}+6${off} ${dim}-1${off}"
    sleep 0.6
    report blocked "Bash: cargo test -p limits" kind=permission
    printf '\n%s\n' "${yellow}?${off} Allow ${bold}Bash: cargo test -p limits${off}  [y/n]"
    read -r -t 8 _ || true
    report working
    say 0.2 "${cyan}●${off} Bash cargo test -p limits"
    say 1.2 "  ${green}✓${off} 24 passed ${dim}(1.8s)${off}"
    say 0.8 "${cyan}●${off} Edit CHANGELOG.md ${green}+2${off}"
    sleep 0.6
    report "done" "Rate limit per account added, 24 tests pass"
    say 0 "\n${green}✓${off} Done: rate limit per account, 3 files changed"
    ;;
  docs)
    report working
    say 0 "${bold}> Document the rate limit in the guide${off}"
    say 1.0 "${cyan}●${off} Read docs/guide/limits.md ${dim}(61 lines)${off}"
    say 1.1 "${cyan}●${off} Read src/limits/account.rs ${dim}(142 lines)${off}"
    say 1.3 "${cyan}●${off} Edit docs/guide/limits.md ${green}+24${off} ${dim}-3${off}"
    say 1.2 "${cyan}●${off} Bash pnpm docs:check"
    say 1.0 "  ${green}✓${off} 0 broken links"
    sleep 0.5
    report "done" "Guide page for the rate limit written"
    say 0 "\n${green}✓${off} Done: docs/guide/limits.md updated"
    ;;
  tests)
    report working
    say 0 "${bold}> Cover the limit with an end-to-end test${off}"
    say 1.2 "${cyan}●${off} Read e2e/accounts.spec.ts ${dim}(203 lines)${off}"
    say 1.4 "${cyan}●${off} Write e2e/rate-limit.spec.ts ${green}+57${off}"
    say 1.6 "${cyan}●${off} Bash pnpm e2e rate-limit"
    say 2.0 "  ${green}✓${off} 3 passed ${dim}(4.2s)${off}"
    say 1.5 "${cyan}●${off} Bash pnpm e2e"
    say 2.5 "  ${green}✓${off} 118 passed ${dim}(41s)${off}"
    sleep 0.5
    report "done" "End-to-end test for the rate limit added"
    say 0 "\n${green}✓${off} Done: e2e/rate-limit.spec.ts"
    ;;
esac

# Stay, so the terminal keeps its output and its done status for the rest of the recording.
while :; do sleep 3600; done
