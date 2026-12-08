# Remote machines

poimen can show spaces and agents of another computer next to your own. It reaches the machine over **ssh**; no port is opened and poimen stores no password or key.

<Screenshot src="machines-dark.png" light="machines-light.png" alt="Settings, Machines: one connected machine with its checks and one that is offline with the command to try" caption="Settings > Backend > Machines: a connected machine with its check and an offline one (demo data)." />

## Supported targets

| Machine | Install from the app | Shell of the ssh connection |
| --- | --- | --- |
| Linux (x86_64, aarch64) | yes | the login shell (POSIX) |
| macOS (arm64) | not yet: put `poimen-server` and `poimen-pty-host` on the `PATH` yourself | the login shell (POSIX) |
| Windows (x86_64) | yes: see [Windows](#windows) | Windows PowerShell 5.1 or PowerShell 7+ |

## Add a machine

In your config, `machines` lists them:

```json
{ "machines": [{ "name": "build-box", "ssh": "me@build-box" }] }
```

`ssh` is a target as in `~/.ssh/config` (a `Host` alias or `user@host`). The settings suggest the hosts of your ssh config. `reposDir` says where repositories live on the machine (`~/Source/{owner}/{repo}` by default).

poimen keeps one connection per machine with `ssh -T -o BatchMode=yes <target> poimen-server stdio`, so the machine needs `poimen-server` and key-based login. The sidebar shows a machine as *connecting*, *connected*, *offline* (with the ssh error) or *incompatible* (another protocol version). A dropped connection is retried with a growing delay, or at once from *Reconnect*.

## Install or update the server

If a machine has no server or an old one, the machines page offers **Install** or **Update**. It shows what it will do first and runs nothing before you confirm: it downloads the release archive of the app's own version, checks its checksum, copies the server (and the [console](/guide/console#attach-from-a-phone), when the release archive holds it) into `~/.local/bin` over the ssh connection and verifies the versions. A failed step removes its staging and keeps the old files. [Hooks](#agent-hooks) are a separate step.

## Windows

A Windows machine needs OpenSSH Server whose `DefaultShell` is Windows PowerShell 5.1 or PowerShell 7 or later. `cmd`, the default of OpenSSH, and other shells such as Git Bash are not supported. This is the shell of the ssh connection only; in a terminal you can run any shell.

**Install** puts the server into `%LOCALAPPDATA%\poimen-server\machine\<version>\`, names that version in the text file `current` next to it, removes older versions that nothing runs from, and sets `"os": "windows"` in the machine's entry. It needs no administrator rights and stops no process: when the same version is running there, its files are locked and the install says so. `serverPath` and the machine's `PATH` are not used.

## Agent hooks

Agents report *working*, *blocked* and *done* only with the hooks installed on the machine. The machine's check (on the machines page, or *Check* in the sidebar) shows the command for each agent with missing hooks; copy it and run it in a terminal on the machine. On Linux and macOS it is `poimen integration install claude` (or `copilot`). On Windows it is a PowerShell command with the full path, such as `& 'C:\Users\me\AppData\Local\poimen-server\machine\<version>\poimen.exe' integration install claude`. After an update of the server on a Windows machine, run it again.

This works on Linux (x86_64 and aarch64), on a Mac with Apple Silicon (`aarch64-apple-darwin`) and on Windows (x86_64); an Intel Mac and Windows on arm64 are refused. If the release of your app's version has no archive for the machine, the install stops before anything is sent.

## What works

The spaces of a machine appear in the sidebar. Their agents count in attention, the dock badge, notifications and sounds. You can rename, close, split, start agents and send prompts on them, run **Start task** there, and clean up merged tasks. An image pasted or dropped on a remote terminal (png, jpeg, gif or webp, at most 20 MiB) is sent to the machine and its path there is typed; the machine's server removes it after 24 hours. Runs of a machine show in the Runs view. When the machine is offline its last state stays visible, dimmed, and actions say why they are disabled. A drop closes poimen's connections only, never a remote terminal.
