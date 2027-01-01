# Questions and answers

Short answers to what people ask most, with links to the pages that say more.

<Screenshot src="settings-server-dark.png" light="settings-server-light.png" alt="Settings, Backend, Server: the version, state, socket and log path of poimen-server with the button Restart server, the switch Run terminals at a low CPU share and the terminal history options" caption="Many answers start in Settings > Backend > Server: the server, its log and the hooks of your agents (demo data, follows the site theme)." />

## At a glance

| What you see | What to do |
| :-- | :-- |
| An agent shows no status | Install or repair its hooks, then restart the agent, see [below](#an-agent-shows-no-status). |
| The status bar says "poimen-server … is running, … is installed" | Click **Restart server** or **Later**, see [below](#poimen-says-the-server-is-outdated). |
| The status bar says "unreachable" | Click **Retry** in the sidebar; the message names the reason. |
| A tab says "Read-only: another client controls this terminal" | Click **Take over**, see [below](#a-terminal-is-read-only-or-does-not-take-my-keys). |
| A tab says "Stream closed" | Click **Reconnect**. |
| A machine stays *offline* | Check its ssh login, see [below](#a-remote-machine-does-not-connect). |
| Something else | Run `poimen doctor`, then look at the [logs](#where-are-the-logs). |

## Agents and terminals

### An agent shows no status

poimen learns whether an agent works, waits or is done only from the agent's hooks.

1. Open **Settings > Backend > Server** and scroll to **Agent hooks and MCP**. Each agent CLI has a row with the state of its hooks and its MCP entry.
2. Click the button of the row: **Install hooks**, **Repair** or **Add MCP server**. *Repair* is offered after an update of Claude Code, when its new version knows hook events that are not installed yet.
3. Restart the agent. An agent reads its hooks when it starts, so one that was already running reports nothing until it starts again.

From a shell the same is `poimen integration install claude` (or `copilot`, `gemini`, `codex`, `opencode`), and `poimen doctor` shows per agent whether the hooks and the MCP entry are there. A hook that cannot report writes the reason to [`hooks.log`](#where-are-the-logs). On a [remote machine](/guide/remote-machines#agent-hooks) the hooks are installed on the machine itself. More in [Agents](/guide/agents).

### A terminal is read-only or does not take my keys

A terminal has one controller at a time, the client whose keys it takes. When another client already controls it, for example the [`poimen` console](/guide/console), the tab opens read-only and says so: "Read-only: another client controls this terminal". poimen never takes the terminal by itself.

1. Click **Take over** in the banner of the tab.
2. The tab now types into the terminal, and the other client loses the control.

The mode button in the status bar (`Input` or `Read-only`, the tab shows `IN` or `RO`) switches the open tab between input and read-only; it is disabled while another client controls the terminal. With `terminal.autoControl: false` in your settings every tab opens read-only.

If the tab says "Stream closed" with a reason, click **Reconnect**. A terminal whose process ended keeps its last screen and takes no input.

### Does closing poimen stop my agents?

No. The terminals and the agents in them belong to `poimen-server`, which keeps running when you close a tab, a window or the app. Open poimen again, or run `poimen` in a shell, and they are all there.

### How do I stop the server and all terminals?

Run **Quit poimen and stop server** from the command palette (`CmdOrCtrl+Shift+P`). A dialog lists the terminals that end; **Quit and stop server** stops the server, ends every terminal and quits poimen. Apart from that, poimen stops the server only to restart an outdated one, see the next section.

## Server and updates

### poimen-server ended unexpectedly

The terminals keep running. poimen starts the server again by itself, the new server takes them over, and the notification center names `server.log`, where to look for the cause. If it ends again within ten minutes, or does not start, the sidebar shows the reason and **Retry**. A server you or another client stopped on purpose stays stopped.

### poimen says the server is outdated

After an update the old `poimen-server` still runs, because it keeps your terminals. When a restart loses nothing, poimen restarts it by itself and says so. Otherwise the status bar shows "poimen-server &lt;old&gt; is running, &lt;new&gt; is installed":

- **Restart server** shows which terminals end and which keep running in the new server, and restarts it after you confirm.
- **Later** keeps the old server until the app is started again.

**Restart server…** in **Settings > Backend > Server** does the same at any time.

### How do I update?

Click **Check for updates** at the right of the status bar. If there is a new version, the status bar shows **Update available**; click it, read the release notes and choose **Install and restart**. poimen checks only when you click, never by itself. To read what changed, run *Release Notes* from the command palette or open **Settings > General > Release notes**; poimen loads the notes from GitHub only then. After an update it offers them once. Your terminals keep running during the update.

- **Homebrew:** poimen updates itself, so `brew upgrade` skips the cask.
- **Linux `.deb` and `.rpm`:** install the package of the new release; only AppImage, Windows and macOS installs update themselves.

### How do I uninstall poimen?

1. Optional: remove the hooks and the MCP entry from your agents with `poimen integration uninstall claude` (and `copilot`, `gemini`, `codex`, `opencode` if you installed them). Other entries in the agents' settings stay untouched.
2. Stop the server with **Quit poimen and stop server** (see [above](#how-do-i-stop-the-server-and-all-terminals)). Otherwise it keeps running with its terminals after the app is gone.
3. Remove the app:
   - **Homebrew:** `brew uninstall --cask poimen`; with `--zap` it also removes the settings and the server state.
   - **Debian, Ubuntu:** `sudo apt remove poimen`.
   - **Fedora, openSUSE:** `sudo dnf remove poimen` (or `sudo rpm -e poimen`).
   - **macOS `.dmg`:** move `poimen.app` from `Applications` to the trash.
   - **Windows:** uninstall poimen in the Windows settings like any other app.
4. Optional: delete your settings, `~/.config/poimen`, and the server state with its logs, `~/.local/state/poimen` (Windows: `%LOCALAPPDATA%\poimen-server`).

### Where are the logs?

In the server's state directory, next to its `server.json`:

| System | Directory |
| :-- | :-- |
| macOS and Linux | `~/.local/state/poimen` (`$XDG_STATE_HOME/poimen` when set) |
| Windows | `%LOCALAPPDATA%\poimen-server` |

- `server.log`: what the server did (start, terminals that ended, errors, a panic of the server). **Settings > Backend > Server** shows its path.
- `hooks.log`: every agent hook that could not report, with the reason.
- `hosts/<terminal id>.log`: the error output of the process that owns one terminal.
- `agents.log` (and the older `agents.log.1`): what agents did through `poimen mcp`, and who or what allowed it. `poimen agent-log` prints it, see [The agent log](/guide/mcp#the-agent-log).

A panic (a crash from a bug in poimen) of the server is a line with `panicked at` in `server.log`; one of the process that owns a terminal is such a line in its host log. `poimen doctor` shows the newest one.

The logs never hold terminal output, input or prompts, except for what the message of a panic may quote (it is cut at 500 characters). For a bug report, `poimen doctor --bundle <file>` writes the result of its checks and the end of these logs into one local file; it holds no names, directories, commands or agent messages from `server.json`, and it does not include `agents.log`.

## Installation

### Why does my system warn about the installer?

The Windows installers are not code-signed yet, so Windows SmartScreen warns on the first start: click **More info**, then **Run anyway**. The macOS app of a stable release is signed and notarized and needs no workaround; only an rc or beta build may be unsigned, see [Installation](/guide/installation#macos-apple-silicon). To check that a file is the one the release workflow built, compare it with `SHA256SUMS` or verify its attestation, see [Verify the download](/guide/installation#verify-the-download).

### Is there anything special on Windows?

- Start poimen normally, **not as administrator**. If poimen says access to `poimen-server` was denied, a server started elevated is running: quit it in the Task Manager and start poimen again.
- The agent hooks run through PowerShell. A Claude Code version that cannot run hooks in PowerShell reports no status.
- Terminals run through ConPTY, so the cursor can flicker during output.
- Microsoft Defender may warn about `poimen-server.exe`, which is not signed either.
- A Windows computer cannot be added as a remote machine.

The full list is under [Windows](/guide/installation#windows-x64).

### Is there a build for Intel Macs?

No. On an Intel Mac, build poimen from source, see the [CONTRIBUTING.md](https://github.com/GravionLabs/poimen/blob/main/CONTRIBUTING.md#development).

## Remote machines

### A remote machine does not connect

poimen connects with `ssh -T -o BatchMode=yes <target> poimen-server stdio`, so it can ask for nothing. The sidebar shows the ssh error under the machine.

1. Run that command in a terminal yourself. It must start without a password or a host key question: use key-based login, and connect once by hand to accept the host key.
2. If the machine has no server or an old one (*incompatible*), click **Install** or **Update** on **Settings > Backend > Machines**.
3. Click **Reconnect** under the machine.

Supported are Linux (x86_64 and aarch64) and Macs with Apple Silicon. More in [Remote machines](/guide/remote-machines).

## Still stuck?

Run `poimen doctor`: it checks the console, the server, the agent CLIs with their hooks and MCP entries, `gh` and `git`, one line each, see [Doctor](/guide/console#poimen-doctor). Report a bug on [GitHub Issues](https://github.com/GravionLabs/poimen/issues) with what you did, what you expected and what happened, and attach the file of `poimen doctor --bundle`.
