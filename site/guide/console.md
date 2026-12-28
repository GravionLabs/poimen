# Console: setup and CLI

The `poimen` binary is a second client of the same `poimen-server` the app uses. It shows and steers the same spaces, tabs and terminals from a shell: over ssh, in a terminal next to the app, or on a machine without a desktop. Everything you do in it goes through the server, so the app and the console always show the same layout, focus and agent status.

The binary has two faces:

- **`poimen`** without arguments opens the TUI, a full-screen text UI; it has a page of its own: [Terminal UI (TUI)](/guide/tui).
- **`poimen <command>`** runs one [CLI command](#the-cli) and exits, for scripts and agents.

For agents there is also `poimen mcp`, an MCP server; it has a page of its own: [MCP server](/guide/mcp).

## Setup

### Where the binary is

[Installation](/guide/installation#console) lists it per system. In short: every app installer ships `poimen`; on Linux the app's `.deb` and `.rpm` install `/usr/bin/poimen`.

### The server must run

The console talks to a `poimen-server` and, when none runs on your machine, starts one itself: the `poimen-server` next to the `poimen` binary, else the one on your `PATH`. The started server keeps running after the command or the TUI ends; the console waits up to 10 seconds for it to answer. A server that already runs, such as the app's, is used as it is.

The console starts none:

- inside a poimen terminal (`POIMEN_SOCKET` is set), where it uses that terminal's server,
- on your machine with [`--machine`](#remote-machines-machine-and-poimen-machines): no local server is started, and the machine's own server is started on the machine when none runs there,
- for `poimen machines`, `open`, `skills`, `doctor`, `integration`, `sandbox setup`, `--help` and `--version`.

On a machine without the app (a server, a VM) install the `poimen-cli` package of the release (`.deb` or `.rpm`, it conflicts with the app package). It holds the console `poimen`, the server `poimen-server` and its PTY host `poimen-pty-host`, all in `/usr/bin`. Installing it starts no server: the console starts one per user with the first command that needs it. You can also start it yourself:

```sh
nohup poimen-server >/dev/null 2>&1 &   # one per user; a second start exits
poimen doctor
```

Installing a newer package over a running server keeps its terminals; the new server runs after you stop the old one and start it again.

Without the package (another system, or no root), download `poimen-<version>-<target>.tar.gz` (the console only) and `poimen-server-<version>-<target>.tar.gz` (Linux x86_64 and aarch64, macOS Apple Silicon; it holds `poimen-server` and `poimen-pty-host`, which must stay in the same directory):

```sh
mkdir -p ~/.local/bin
tar -xzf poimen-server-<version>-x86_64-unknown-linux-musl.tar.gz -C ~/.local/bin
nohup ~/.local/bin/poimen-server >/dev/null 2>&1 &
```

The app can also install the server on a machine for you over ssh, see [Remote machines](/guide/remote-machines). It installs the console next to it when the release archive of the app's version holds one.

### Which server it talks to

Inside a poimen terminal the console uses the server of that terminal (`POIMEN_SOCKET`). Everywhere else it uses the default socket of your user. From your laptop, [`--machine <name>`](#remote-machines-machine-and-poimen-machines) reaches the server of a configured machine over ssh. You can also run `poimen` on that machine (`ssh -t host poimen` for the TUI, `ssh host poimen ls` for a command).

### Check the setup

`poimen doctor` tells you what is missing. See [Doctor](#poimen-doctor).

## The CLI

Most commands make one request to the server and exit; [`wait`](#poimen-wait), [`session run`](#poimen-session-run) and `attach` stay until something happens or their work ends. Read commands take `--json` for scripts. `poimen --help` prints the overview, `poimen --version` the version.

<Screenshot src="console-cli-dark.png" light="console-cli-light.png" alt="A shell: poimen status t2 shows the api agent blocked with the message Bash: cargo test -p limits, poimen send t2 --enter y answers it, and the next poimen status t2 shows it working" caption="A blocked agent answered from a shell: status, send, status again (demo agents)." />

Terminal and space ids are short strings such as `t42` and `s9`. `poimen ls` shows them; inside a poimen terminal your own id is in `$POIMEN_TERMINAL_ID`.

### `poimen ls`

```sh
poimen ls [--json]
```

All spaces with their tabs and terminals: id, name, directory; per tab `tab`, its id and name, and under it its terminals (a terminal in no tab, such as an ended one, stands right under the space); per terminal id, name, state (`running`, `exited`, `exited(<code>)`) and agent (`<kind>:<status>` or `-`).

```text
s9  poimen  /home/me/src/poimen
  tab tb3  claude
    t36  claude  running  claude-code:working
  tab tb4  zsh
    t42  zsh  running  -
```

`--json` prints one array of spaces, each with its `terminals` and `tabs` (the split trees), in the server's shapes ([protocol](https://github.com/GravionLabs/poimen/blob/main/docs/protocol.md)).

### `poimen limits`

```
poimen limits [--json]
```

The usage limits of your agent accounts and whether new agents are gated (see [Agents](/guide/agents#tokens-and-claude-limits)). Without `--json` a short table; with it the object of the MCP tool [`limit_state`](/guide/mcp). The exit code is 0 also when an account is gated, so a script reads `gated`:

```
poimen limits --json | jq -e '.accounts[] | select(.account == "default") | .gated == false'
```

`gated` is `"unknown"` without a reading from the last 30 minutes. The server reads an account while one of its agents runs or the app or the TUI is open. It reads this machine only (no `--machine`).

### `poimen agent-log`

```sh
poimen agent-log [--since <time or duration>] [--caller <terminal>] [--space <id or name>] [--json]
```

Prints [the agent log](/guide/mcp#the-agent-log) of this computer, the older `agents.log.1` first: which agent wrote where through `poimen mcp`, the confirmations and the grants. It reads the files in the server's state directory and needs no running server, so it takes no `--machine`.

- `--since`: how long ago (`30s`, `15m`, `2h`, `7d`) or a time in UTC (`2026-12-27` or `2026-12-27T13:05:00Z`).
- `--caller`: the lines of one terminal, by its id.
- `--space`: the lines that name a space, by its id or name.
- `--json`: the lines as they are in the file, one JSON object each.

A line it cannot read is skipped. Without a log it prints nothing.

### `poimen devices`

```sh
poimen devices pair [--relay <url>]
poimen devices list [--json]
poimen devices revoke <id|name>
poimen devices approvals <id|name> on|off
```

The phones paired with the server of this machine, for a machine without the app. `pair` prints a QR code and the offer as a URI, waits up to 5 minutes for the phone, then shows its name and a check code and asks `[y/N]`: compare the code with the one on the phone and type `y`; any other answer rejects the phone. The offer holds a one-time secret, so do not share it; `pair` therefore refuses to run unless stdin and stdout are terminals (no pipe or redirect). The relay is `relay.url` in `config.json`, or `--relay`.

`revoke` unpairs a phone and ends its connections. `approvals` sets whether a phone may approve permission requests of an agent; it is off for a new phone. A name that several phones share is refused, use the id from `list`.

These commands work on the local server only and refuse `--machine`; on a remote machine run them over ssh (`ssh -t host poimen devices pair`).

### `poimen open`

```sh
poimen open <owner/name>#<n> [--pr <n>]
poimen open <link>
```

Opens the dialog of an item in the app on this computer, without a browser: issue `<n>` of the repository and, with `--pr`, the pull request that belongs to it. `<link>` is a `poimen://task?repo=<owner/name>&issue=<n>&pr=<n>` link (`pr` is optional). Both forms are checked the way the app checks a link; a refused one exits with 2 and the reason, and nothing is started. The app asks before it does anything, as for a link in the browser.

```sh
poimen open 'GravionLabs/poimen#12' --pr 34
poimen open 'poimen://task?repo=GravionLabs/poimen&issue=12'
```

The command hands the link to the system (`open` on macOS, `xdg-open` on Linux, the URL handler on Windows) and exits with 0 once that took it; an opener that still runs after 10 seconds counts as having taken it. Windows' URL handler reports no failure, so there the command first checks that `poimen://` is registered. It exits with 3 when the system cannot open the link: the command needs the installed app, which registers `poimen://` links (the AppImage does not). It needs no running server and refuses `--machine`.

### `poimen skills`

```sh
poimen skills list [--json]
poimen skills get <topic> [--reference <name>] [--full] [--json]
poimen skills install [--agent <id>] [--dry-run] [--json]
poimen skills uninstall [--agent <id>] [--json]
```

The guides for agents that are compiled into the binary, so their text always matches the installed version. `list` names the topics, `get poimen` prints the guide and names its references (`--full` adds them all). `install` writes a short skill per guide into the skill directory of each agent that is set up (`~/.claude/skills`, `~/.copilot/skills`, `~/.config/opencode/skills`), which tells the agent to run `poimen skills get`; `--dry-run` only lists what it would do, `uninstall` removes them. A file you changed is kept. In the app the same is **Install skills** under **Settings > General > Setup**, section *Agent skills*.

### `poimen status`

```sh
poimen status <terminal> [--json]
```

One terminal, the same line as in `ls`, plus the agent's last message when there is one (for a blocked agent: what it asks). `--json` prints the terminal object.

### `poimen new`

```sh
poimen new <space> [--name <name>] [-- <command> [args..]]
```

Creates a terminal in a space and prints its id. `<space>` is an id or an exact name; when several spaces share the name, use the id. Without a command it starts your shell; everything after `--` is the command, taken as it is.

```sh
poimen new poimen --name build -- cargo build --release
id=$(poimen new s9) && poimen send "$id" --enter "git status"
```

### `poimen space`

```sh
poimen space new <dir> [--name <name>] [--trust | --without-commands]
poimen space rename <space> <name>
poimen space close <space> [--yes]
```

`new` makes a space for a directory, with the layout the app would build, and prints its id (the name defaults to the directory's name). With [`--machine`](#remote-machines-machine-and-poimen-machines), `<dir>` is a directory on the machine: give an absolute path (a relative one is a usage error). It is sent as you typed it, and the machine's server checks it and reads its project file. When the project file has commands you have not trusted, nothing is made: the command exits with 1 and prints the commands and their hash. Run it again with `--trust` to run them (stored for that content, as in the app) or `--without-commands` to build the panes without them. `close` ends the space's terminals; it asks nothing but is refused while one of them runs an agent, unless you pass `--yes`. `<space>` is an id or an exact name.

### `poimen tab`

```sh
poimen tab new <space> [--name <name>] [-- <command> [args..]]
poimen tab rename <tab> <name>
poimen tab close <tab> [--yes]
poimen tab split <terminal> right|down [--ratio <r>] [-- <command> [args..]]
poimen tab focus <tab> [<terminal>]
```

`new` opens a tab in a space and prints the tab id; without a command it runs your shell. `split` splits the pane of a terminal (the new one is right of or below it; `--ratio` is the share the old pane keeps, above 0 and below 1) and prints the new terminal's id. `close` ends the tab's terminals, refused while one runs an agent unless `--yes`. `focus` makes the tab (and the terminal in it) the focused one for every client. `<tab>` is an id or an exact name; when several tabs share the name, use the id.

### `poimen send`

```sh
poimen send <terminal> [--enter] [--] <text..>
```

Types the text into the terminal as it is, as if you had typed it. The words are joined with single spaces. `--enter` presses Enter after it. Put `--` before text that starts with a dash.

### `poimen prompt`

```sh
poimen prompt <terminal> [--] <text..>
```

Prompts the agent in a terminal. Unlike `send` it checks the agent first and is **refused** (exit 1) while the agent is working or blocked, or when no agent has reported in that terminal. After sending it waits up to 10 seconds for the agent to start and prints `started: agent is working`, or `sent, but the agent did not report any activity yet`. Agents report their status through hooks, see [Agents](/guide/agents).

### `poimen session run`

```sh
poimen session run --harness <id> --prompt <text> [--model <m>] [--cwd <dir>] [--space <id>]
                   [--run <id>] [--task <id>] [--env KEY=VALUE].. [--name <n>]
                   [--placement editor|panel] [--close-on-end]
```

Runs one agent session in a new terminal and waits for its end, for scripts. Run it inside a poimen terminal: elsewhere, and with `--machine`, it is refused with exit code 6. A start in another space than your own asks you in the app first (see [MCP server](/guide/mcp)).

| Option | Meaning |
| :-- | :-- |
| `--harness <id>` | Required. The agent to start, an id of your harnesses that has status hooks: `claude`, `copilot`, `gemini`, `codex` or `opencode`. Install its [hooks](#agent-hooks-from-a-shell) first. |
| `--prompt <text>` | Required. The prompt of the session. |
| `--model <m>` | The model to start the agent with. |
| `--cwd <dir>` | The directory of the terminal; by default the space's. |
| `--space <id>` | The space id; by default the space of your terminal. |
| `--run <id>` | The run id of the terminal, also set as `AGENT_EVENTS_RUN`. |
| `--task <id>` | The task of the run. |
| `--env KEY=VALUE` | Adds a variable to the terminal's environment; repeat it for more. |
| `--name <n>` | The tab name; by default the run id (if given) and the first six words of the prompt. |
| `--placement editor\|panel` | Accepted, without an effect yet. |
| `--close-on-end` | Closes the terminal when the command ends, see below. |

Stdout holds one JSON object per line and nothing else; messages go to stderr.

| Line | When |
| :-- | :-- |
| `{"type":"started","terminal":"t43","space":"s9"}` | The terminal exists and the agent reported its start. |
| `{"type":"status","status":"working"}` | The status changed: `working`, `blocked`, `done`, `error` or `gone` (`idle` is not printed). |
| `{"type":"ended","status":"done","terminal":"t43"}` | The last line: `done`, `error` or `gone`. It is missing when the start failed, the connection was lost or a signal ended the wait. |

A `blocked` agent does not end the wait: answer it in its terminal, or with [`poimen send`](#poimen-send).

On Linux and macOS, SIGINT (`Ctrl+C`) and SIGTERM end the wait with exit code 130 or 143 and leave the terminal and its agent running.

`--close-on-end` ends the agent instead: it types the harness's `exitInput` (`/exit` or `/quit`), waits up to 3 seconds for the agent to leave and closes the terminal. It does so after `done`, `error` or `gone`, after a signal and, as far as the server still answers, after a lost connection. The exit code stays the session's. Two cases can leave the terminal open: a signal before the `started` line, and a start that fails after it (the prompt could not be delivered).

This script runs a session, shows its lines and keeps the id of its terminal:

```sh
poimen session run --harness claude --prompt "Run the tests and fix what fails" > session.jsonl
code=$?
cat session.jsonl
terminal=$(jq -r 'select(.type == "started").terminal' session.jsonl)
echo "exit $code, terminal $terminal"
```

```text
{"type":"started","terminal":"t43","space":"s9"}
{"type":"status","status":"working"}
{"type":"status","status":"done"}
{"type":"ended","status":"done","terminal":"t43"}
exit 0, terminal t43
```

### `poimen wait`

```sh
poimen wait <terminal>.. [--timeout <seconds>] [--json]
```

Waits until the first of the terminals is `done`, `error`, `blocked` or `gone`, then prints which and why: the id and the status, for a blocked agent its message, and for a process that exited its exit code. With `--json` one object: `{"terminal": "t36", "status": "blocked", "message": "..."}`, with `exit_code` when there is one. It waits on the server's events and never polls. When several terminals are in such a state already, the first one you named is answered.

| Code | Outcome |
| :-- | :-- |
| 0 | `done` |
| 1 | No server could be started, or the `--machine` one does not answer; the server refused the request, or an argument is no terminal id. |
| 4 | `error` |
| 5 | The connection to the server was lost, or, inside a poimen terminal, no server answers. |
| 7 | `blocked`: the agent waits for an answer. |
| 8 | `gone`: the terminal was closed, its process exited, or no agent runs in it. |
| 9 | Nothing happened within `--timeout`. `--json` prints `{"terminal": null, "status": "timeout"}`. |

- Without `--timeout` it waits without an end. `--timeout 0` only looks.
- A terminal started with a command (`new .. -- cmd`) whose program reports no agent status is waited for until it exits. A shell in which no agent has reported is `gone` at once.
- An id the server no longer lists (`t12`) is `gone`; any other unknown word is an error.
- A `done` whose [verify](/guide/mcp) still runs does not end the wait until the verify ends.
- The status is the current one: an agent that is `done` since before the call ends it at once. `poimen prompt` returns after the agent started, so a `wait` after it waits for the new turn, unless `prompt` said that the agent did not report any activity yet.

### `poimen read`

```sh
poimen read <terminal> [--lines <n>] [--json]
poimen read <terminal> --agent [--json]
```

Prints the end of the screen and scrollback of a terminal as plain text: 50 lines, or `--lines` (1 to 500), at most 64 KiB. It sends nothing and takes no control. With `--agent` it prints the last message of the agent's transcript instead (Claude Code, Copilot CLI and Codex CLI with [poimen's hooks](/guide/agents)); it fails when there is no such message. Control characters are left out of the text.

### `poimen close`

```sh
poimen close <terminal> [--yes]
```

Closes one terminal and ends its processes. As `tab close`, it is refused while the terminal runs an agent, unless you pass `--yes`.

### `poimen attach`

```sh
poimen attach [--control [--takeover]] <terminal>
```

Shows one terminal in your terminal, without the TUI around it.

- By default it **observes**: you see the output and your keys go nowhere.
- `--control` sends your input and makes your window size the terminal's size. When another client controls it, the command fails.
- `--takeover` (only with `--control`) takes the control from that client.

`Ctrl+B d` detaches (the configured `console.prefix` when it is a Ctrl+letter key); `Ctrl+B Ctrl+B` sends one `Ctrl+B`. When it ends it says why: detached, the terminal exited (with its code), the server detached you (for example another client took over), or the connection ended.

### Remote machines: `--machine` and `poimen machines`

```sh
poimen --machine <name> [<command>]
poimen machines [--json]
```

`--machine <name>` before any command (or alone, for the TUI) talks to the `poimen-server` of a machine from `machines` in `config.json` instead of the local one. It connects the way the app does, with `ssh -T -o BatchMode=yes <target> poimen-server stdio`, so the key must work without a prompt and the machine needs `poimen-server` (see [Remote machines](/guide/remote-machines)). The local server is not started. `poimen mcp`, `poimen doctor`, `poimen sandbox setup`, `poimen open` and `poimen integration` stay local and refuse `--machine`.

`poimen machines` lists the configured machines and whether their server answers (`connected`, `offline` with ssh's error, or `incompatible` with both protocol versions). When a command cannot run, it says why in the app's words (a missing server, an older or newer server, a key or host key problem) and prints the command to try; poimen runs nothing itself.

### `poimen doctor`

```sh
poimen doctor [--json] [--bundle <file>]
```

Checks the setup, one line per check, `ok`, `warning` or `error`: the console, the server (answers, version, protocol, outdated or incompatible), the `poimen-pty-host` next to it, `server.json` (parses, counts, an interrupted save or a damaged copy), the newest panic of the server or of a `poimen-pty-host` in their [logs](/guide/faq#where-are-the-logs) (a `warning` with its time, for as long as the log holds it), the agent CLIs `claude`, `copilot`, `gemini`, `codex` and `opencode` with their hooks and MCP entry, `gh` and `git`, and the [sandbox dependencies](#sandbox-dependencies). It works without a running server and fixes nothing itself (hooks: [Agent hooks from a shell](#agent-hooks-from-a-shell)).

- `--json` prints one JSON document (`checks[]` with `id`, `status`, `detail`).
- `--bundle <file>` also writes a local JSON file for a bug report: the report, the shape of `server.json` (ids and counts, no names, directories, commands or messages), the newest panic lines (up to 20) and the last 200 KiB of the server, hook and host logs. The file is private, never overwrites an existing one and is never uploaded. Read it before you send it.

Exit code 0 when no check is an error, else 1.

#### Sandbox dependencies

What the experimental agent sandbox needs on this machine. The sandbox is off by default, so a missing part is a warning. On Windows there are no sandbox checks.

| Check | Linux | macOS |
| :-- | :-- | :-- |
| `sandbox-srt`: `srt` of the expected version, [downloaded or on `PATH`](/guide/sandbox#set-up-srt) | yes | yes |
| `sandbox-bwrap`: `bubblewrap` 0.5 or newer | yes | |
| `sandbox-socat`: `socat` | yes | |
| `sandbox-rg`: `ripgrep` | yes | |
| `sandbox-userns`: a test run of `srt`, which needs a working user namespace | yes | |

A missing Linux package is reported with its `apt`, `dnf` and `pacman` install command, a missing `srt` with `poimen sandbox setup`.

In a WSL distribution two more checks run:

- `sandbox-wsl-interop`: Windows programs cannot start from the sandbox. `poimen doctor` starts `cmd.exe` once outside and once in a test run that hides what the sandbox hides (`/mnt`, every other Windows drive, the interop sockets and `WSL_INTEROP`). A warning means a sandboxed agent could start Windows programs; turn interop off for the distribution (`[interop] enabled=false` in `/etc/wsl.conf`). With interop off the check is ok.
- `sandbox-wsl-repos`: the directories of the spaces lie where the sandbox does not hide them, not on a Windows drive such as `/mnt/c` and not elsewhere under `/mnt`. Clone the repository into your Linux home and open that folder as the space. With the sandbox off (profile `none`) this is no warning.

### `poimen sandbox setup`

```sh
poimen sandbox setup
```

Makes `srt`, the engine of the agent sandbox, available on this machine: it uses the expected version when it finds one, and otherwise downloads and checks it (see [Set up `srt`](/guide/sandbox#set-up-srt)). It needs no running server. Exit code 1 with the reason when it cannot, for example on Windows.

### Exit codes

`session run`, `open` and [`wait`](#poimen-wait) have codes of their own. `—` marks a code a command does not return.

| Code | `session run` | `open` | `wait` | All other commands |
| :-- | :-- | :-- | :-- | :-- |
| 0 | The session ended with `done`. | The system took the link. | `done` | Done. |
| 1 | No server, or the `--machine` one does not answer. | — | No server could be started, or the `--machine` one does not answer; the server refused the request, or an argument is no terminal id. | The request failed: no server, unknown terminal or space, a refused prompt or close, a doctor error; for `attach` and the TUI also a signal or a connection the server ended. |
| 2 | Usage error. | Usage error or a refused link. | Usage error. | Usage error: unknown command or option, a missing argument, an unknown skill topic. |
| 3 | The start failed: unknown harness or space, a harness without hooks, the agent did not start or take the prompt. | The system could not open the link. | — | — |
| 4 | The session ended with `error` or `gone`. | — | `error` | — |
| 5 | The connection to the server was lost. | — | The connection to the server was lost, or, inside a poimen terminal, no server answers. | — |
| 6 | Permission refused: not in a poimen terminal, or the start was not allowed. | — | — | — |
| 7 | — | — | `blocked` | — |
| 8 | — | — | `gone` | — |
| 9 | — | — | Nothing happened within `--timeout`. | — |
| 130 | SIGINT ended the wait. | — | — | — |
| 143 | SIGTERM ended the wait. | — | — | — |

The reason of a failure is on stderr; after a command line that cannot be parsed, the usage follows.

### Scripting examples

Wait for an agent, print its last message and close its terminal; a blocked, failed or closed agent ends the script too:

```sh
poimen wait t36 --timeout 3600 || exit
poimen read t36 --agent
poimen close t36 --yes
```

All blocked agents:

```sh
poimen ls --json | jq -r '.[].terminals[] | select(.agent.status == "blocked") | "\(.id) \(.name)"'
```

For agents that lead other agents, the [MCP server](/guide/mcp) is the better tool: it waits on the server's events instead of polling.

## Agent hooks from a shell

`poimen integration` installs the hooks (they keep calling `poimen-server hook ...`):

```sh
poimen integration install claude    # or copilot, gemini, codex, opencode
poimen integration status claude
poimen integration uninstall claude
```

`poimen-server integration` still works for one release and prints a deprecation note on stderr. `--settings <path>` names the agent's file instead of its default. The same step registers the [MCP server](/guide/mcp) for each of them (for opencode in `~/.config/opencode/opencode.json` or `opencode.jsonc`). `poimen doctor` shows what is installed.

## What the console does not do (yet)

- The GitHub, Changes, Flow and Runs views exist only in the app. The TUI [starts tasks from issues](/guide/tui#command-palette) (on the local server only) and its sidebar can name the pull request of a branch (the `pr` token), but the console has no view of pull requests or diffs.
- No settings dialog: you set up the TUI in `config.json` and with color schemes in `themes/`, which it [reloads while it runs](/guide/tui#configuration).
- No task start on a machine: with [`--machine`](#remote-machines-machine-and-poimen-machines) the palette of the TUI has no `Task: Start from issue` entry, as a task start needs the local server.
- No project commands and presets on a machine: with [`--machine`](#remote-machines-machine-and-poimen-machines) the palette of the TUI has no `Project:` and no `Preset:` entries, as the console does not read the project file of the machine for them.
- No machine switching inside the TUI: it talks to one server, the local one or the one of [`--machine`](#remote-machines-machine-and-poimen-machines).
