# Installation

## Prerequisites

None. The installers bundle `poimen-server`, the terminal server poimen runs every terminal in. poimen starts it detached when nothing answers on its socket, and never stops it, so your terminals and agents keep running when you close the app.

Optional: Claude Code, GitHub Copilot CLI, Gemini CLI, Codex CLI or opencode. On the first start the setup dialog offers to install their hooks (`poimen integration install`), which report whether an agent works, waits or is done, and an MCP entry so agents can look around in poimen; "Not now" is remembered. The GitHub views need the GitHub CLI (`gh auth login`).

### Coming from herdr

The herdr backend was removed. Your spaces and terminals of herdr are not moved. If you leave herdr, remove its agent hooks so they do not report next to poimen's: run `herdr integration uninstall` for each agent you installed them for. An old `backend`, `herdr.autoStart` or `colorSchema: "herdr"` in `config.json` is ignored.

## Download

Get the installer for your system from the [download page](/download) or from the [latest release](https://github.com/GravionLabs/poimen/releases/latest) on GitHub.

### Verify the download

What is signed in a stable release:

| File | Signature |
| --- | --- |
| The macOS app (`.dmg`, Homebrew cask) with the `poimen-server` and `poimen` inside it | Developer ID, notarized by Apple |
| The macOS `poimen-server` archive and `srt` | Developer ID, notarized by Apple |
| The Windows installers and executables | None yet, see the [code signing policy](/download#code-signing-policy) |

The console-only archive for macOS (`poimen-<version>-aarch64-apple-darwin.tar.gz`) carries no Developer ID signature. A pre-release (rc or beta) build may be unsigned.

Each release also carries a `SHA256SUMS` file and a build provenance attestation, so you can check that a file is unchanged and was built by poimen's release workflow on GitHub.

Checksum: download `SHA256SUMS` from the same release and compare the line of your file.

- **Windows (PowerShell):** `(Get-FileHash .\poimen_<version>_x64-setup.exe -Algorithm SHA256).Hash`, then compare it with the line in `SHA256SUMS` (the case does not matter).
- **macOS:** `shasum -a 256 -c SHA256SUMS --ignore-missing`
- **Linux:** `sha256sum -c SHA256SUMS --ignore-missing`

Provenance, with the [GitHub CLI](https://cli.github.com/):

```sh
gh attestation verify poimen_<version>_x64-setup.exe --repo GravionLabs/poimen
```

It succeeds only for a file that the release workflow of `GravionLabs/poimen` built. A verified file can still make Windows SmartScreen or Microsoft Defender warn on the first runs of a new version, because they rate unsigned files by how often they have been seen.

## macOS (Apple Silicon)

### Homebrew

```sh
brew install --cask gravionlabs/tap/poimen
```

The cask installs the app of the latest stable release into `Applications` and links the `poimen` console onto the `PATH`. poimen updates itself, so `brew upgrade` skips it (`brew upgrade --greedy` does not). `brew uninstall --cask poimen` removes the app; a running `poimen-server` and its terminals keep running. `--zap` also removes the settings (`~/.config/poimen`) and the server state (`~/.local/state/poimen`).

### From the `.dmg`

1. Open the `.dmg` and drag poimen to `Applications`.
2. Start poimen. The app is signed and notarized, so macOS only asks once whether to open an app downloaded from the internet. It connects to `poimen-server` (started if needed) and lists your spaces.

**Pre-release (rc) builds only:** an rc build installs as *Poimen RC* and may be unsigned. Gatekeeper then refuses the first start ("is damaged" or "cannot be opened because the developer cannot be verified"). Remove the quarantine flag of that app once:

```sh
xattr -dr com.apple.quarantine "/Applications/Poimen RC.app"
```

Do not do this for a stable release; if Gatekeeper refuses one, [verify the download](#verify-the-download) and report it.

There is no Intel build; on an Intel Mac, build from source (see [CONTRIBUTING.md](https://github.com/GravionLabs/poimen/blob/main/CONTRIBUTING.md#development)).

## Windows (x64)

1. Run the `.exe` setup (or the `.msi`).
2. Microsoft Defender SmartScreen shows "Windows protected your PC" because the installer is not signed. Click **More info**, then **Run anyway**.
3. Start poimen from the Start menu, **not as administrator**. poimen starts `poimen-server.exe` in the background (no console window), and it keeps running after you close poimen.

How it runs on Windows:

- The terminal server listens on a named pipe that only your user can open. Its state (`server.json`, the pipe's marker `server.sock`, `server.lock`, which guards both) is in `%LOCALAPPDATA%\poimen-server\`. poimen starts a copy of the server from `%LOCALAPPDATA%\poimen-server\bin\<version>\`, so an update can replace the installed one while your terminals keep running.
- A new terminal starts PowerShell 7 (`pwsh.exe`) when it is on the `PATH`, else Windows PowerShell, else `%COMSPEC%` (`cmd.exe`).
- The agent hooks (`poimen integration install claude|copilot`, or the offer on the first start) run through PowerShell: Claude Code entries carry `"shell": "powershell"`, the Copilot file a `powershell` command. Claude Code versions without that field run hooks in Git Bash, where the hook fails harmlessly and no status is reported.
- If poimen says access to `poimen-server` was denied, the server was started elevated (for example by a poimen run as administrator). Quit that server in the Task Manager and start poimen normally.

Known limitations (Windows support is new):

- Terminals run through ConPTY, which reports intermediate cursor positions while it repaints, so the cursor can flicker or jump during output. Input method (IME) composition, for example for CJK text, is only partly anchored. Older Windows 10 builds drop some keyboard sequences (modified keys such as Shift+Enter).
- `poimen-server.exe` is not code-signed either, so Microsoft Defender may warn about it.
- Only x64 is built; Windows on ARM may run it through emulation, untested.

## Linux (x64)

Pick one:

- **AppImage:** `chmod +x poimen_*_amd64.AppImage && ./poimen_*_amd64.AppImage`. The AppImage's mount moves on every run, so poimen starts a copy of the terminal server from `~/.local/share/poimen-server/bin/<version>/` (`$XDG_DATA_HOME` when set), and the agent hooks call the link `~/.local/share/poimen-server/bin/poimen-server`, which stays valid across restarts and updates.
- **Debian, Ubuntu:** `sudo apt install ./poimen_*_amd64.deb`
- **Fedora, openSUSE:** `sudo rpm -i poimen-*.x86_64.rpm` (or `sudo dnf install ./poimen-*.x86_64.rpm`)
- **Arch Linux:** use the AppImage. An AUR package `poimen-bin` is prepared, but it is not published yet.

## Links that open poimen

A `poimen://` link in the browser [opens an item in poimen](/guide/github#opening-an-item-from-a-link). These packages register the scheme:

- macOS: the app, from the `.dmg` or Homebrew, once it is in `Applications`
- Windows: the `-setup.exe` and the `.msi`
- Linux: the `.deb` and the `.rpm`

The AppImage does not register it. There, paste the link into **Open Item from Link…** in the command palette.

## Console

The `poimen` binary (TUI and CLI, see [Console](/guide/console)) ships with every installer and as its own download:

- **macOS:** inside the app at `/Applications/poimen.app/Contents/MacOS/poimen`; the Homebrew cask links it onto the PATH. Without Homebrew, link it onto the PATH with `sudo ln -sf /Applications/poimen.app/Contents/MacOS/poimen /usr/local/bin/poimen`.
- **Windows:** the `-setup.exe` and the `.msi` install `poimen.exe` next to the app and add that directory to your user PATH (open a new terminal afterwards).
- **Linux:** the `.deb` and `.rpm` of the app install `/usr/bin/poimen`. For a host without the app, install the `poimen-cli` package (`.deb` or `.rpm` of the release; it conflicts with the app package). It holds the console and the server: `/usr/bin/poimen`, `/usr/bin/poimen-server` and `/usr/bin/poimen-pty-host`. The package starts no server, see [Console setup](/guide/console#the-server-must-run).
- **AppImage:** the binary is at `squashfs-root/usr/bin/poimen` after `./poimen_<version>_amd64.AppImage --appimage-extract`.
- **Without the app:** the release assets `poimen-<version>-<target>.tar.gz` (Linux musl, macOS) and `.zip` (Windows) hold only the binary. It is not signed with a Developer ID on macOS, nor code-signed on Windows.
- **Pre-release (RC):** the console is installed as `poimen-cli-rc` beside the *Poimen RC* app, and there is no `.rpm`.

Run `poimen doctor` to check the setup.

## Notifications on your phone

poimen-server can run a command or post to a URL when an agent is **blocked** or **done**. It runs in the server, so it works with the app closed. Put it in `~/.config/poimen/config.json` (applied without a restart):

```json
"notify": {
  "timeoutSeconds": 10,
  "blocked": { "command": ["curl", "-sS", "-H", "Title: {agent} is blocked in {space}", "-d", "{text}", "https://ntfy.sh/my-secret-topic"] },
  "done":    { "command": ["curl", "-sS", "-H", "Title: {agent} is done in {space}", "-d", "{text}", "https://ntfy.sh/my-secret-topic"] }
}
```

- `command` is an argv (no shell). `{agent}`, `{space}`, `{status}`, `{text}` and `{machine}` are replaced inside each element. `url` instead gets a JSON POST of the same five fields (`agent`, `space`, `status`, `text`, `machine`); both can be set. The call is made once per agent and transition, ends after `timeoutSeconds` (default 10), and a failure is only a line in `server.log`. `url` needs `curl` on the `PATH` of the server.
- **ntfy:** the example above; subscribe to the topic in the ntfy app. A self-hosted server works the same with its own URL.
- **Pushover:** `["curl", "-sS", "--form-string", "token=<app token>", "--form-string", "user=<user key>", "--form-string", "title={agent} {status} in {space}", "--form-string", "message={text}", "https://api.pushover.net/1/messages.json"]`
- **Telegram:** `["curl", "-sS", "--data-urlencode", "chat_id=<chat id>", "--data-urlencode", "text={agent} {status} in {space}: {text}", "https://api.telegram.org/bot<bot token>/sendMessage"]`

The tokens are in `config.json` in plain text (the file is yours alone; do not export it with them). **Settings > Backend > Notifications** shows what is set and has a **Test** button per status that runs it once with a sample message. The same page has **Send test** for a system notification of this computer.

The phone app ([Phone and relay](/guide/phone)) also notifies while it runs or keeps its connection; with the app closed, only this hook does.

## Build from source

Needs Rust 1.100.1, Node.js 26 and pnpm. See "Development" in [CONTRIBUTING.md](https://github.com/GravionLabs/poimen/blob/main/CONTRIBUTING.md#development), which also builds a portable app without an installer. Inside an organization without access to the public package sources, see [Build poimen for your organization](/guide/organization-build).

## First start

<Screenshot src="setup-dark.png" light="setup-light.png" alt="The dialog Set up poimen at its first step, Tools: the steps 1. Tools to 6. Space at the top, a row per tool with its state (git ok, the GitHub CLI missing with the command gh auth login), the button Check again, and Set up later and Next at the bottom" caption="The first start opens Set up poimen; the Tools step shows what this computer has and the command that closes a gap (demo data, follows the site theme)." />

- The status bar shows "poimen connected" and the sidebar your spaces. If it shows "unreachable", press **Retry**; the message names the reason (for example the server did not answer in 10 s, or it speaks another protocol).
- **How the server starts.** At start (and on **Retry**) poimen asks the `poimen-server` socket. When nothing answers, it starts the `poimen-server` next to the app, else the one on the `PATH` of your login shell, in the background (its own process group, no terminal), and waits up to 10 seconds. A server that answers is never restarted or stopped without your confirmation. One server serves one state directory (`~/.local/state/poimen` by default): a second one that sees another socket path (another `TMPDIR` or `XDG_RUNTIME_DIR`, for example under cron or `su`) refuses to start and names the directory. A home directory shared between machines (NFS) is not supported. A failure shows in the sidebar as one message with the reason and **Retry**, which is there in every disconnected state (start failed, unreachable, reconnecting); poimen does not retry by itself.
- Settings are optional: `~/.config/poimen/config.json`, applied without a restart. See [Settings](/guide/settings).
