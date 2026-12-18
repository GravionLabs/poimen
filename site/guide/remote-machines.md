# Remote machines

poimen can show spaces and agents of another computer next to your own. It reaches the machine over **ssh**; no port is opened and poimen stores no password or key.

<Screenshot src="machines-dark.png" light="machines-light.png" alt="Settings, Machines: one connected machine with its checks and one that is offline with the command to try" caption="Settings > Backend > Machines: a connected machine with its check and an offline one (demo data)." />

## Supported targets

| Machine | Install from the app | Shell of the ssh connection |
| --- | --- | --- |
| Linux (x86_64, aarch64) | yes | the login shell (POSIX) |
| macOS (arm64) | not yet: put `poimen-server` and `poimen-pty-host` on the `PATH` yourself | the login shell (POSIX) |

## Add a machine

In your config, `machines` lists them:

```json
{ "machines": [{ "name": "build-box", "ssh": "me@build-box" }] }
```

`ssh` is a target as in `~/.ssh/config` (a `Host` alias or `user@host`, one word, not an option). `name` is required and unique; an invalid entry warns and is skipped, and the rest loads. The settings suggest the hosts of your ssh config. `reposDir` says where repositories live on the machine (`~/Source/{owner}/{repo}` by default).

poimen keeps one connection per machine with `ssh -T -o BatchMode=yes <target> poimen-server stdio`, so the machine needs `poimen-server` and key-based login. The sidebar shows a machine as *connecting*, *connected*, *offline* (with the ssh error) or *incompatible* (another protocol version). A dropped connection is retried after 1 second, doubling up to 60 seconds, or at once from *Reconnect*; the terminals on the machine keep running while it is disconnected. An incompatible machine gets no further requests. Keys and hosts come from your ssh setup; poimen never asks for, stores or logs a password or a key.

## Install or update the server

If a machine has no server or an old one, the machines page offers **Install** or **Update**. It shows what it will do first and runs nothing before you confirm: it downloads the release archive of the app's own version, checks its checksum, copies the server (and the [console](/guide/console), when the release archive holds it) into `~/.local/bin` over the ssh connection and verifies the versions. A failed step removes its staging and keeps the old files. No process on the machine is stopped, nothing runs with sudo, no profile is edited and no secret leaves your computer. When a non-interactive ssh `PATH` does not find the installed server, poimen saves its path (`$HOME/.local/bin/poimen-server`) as `serverPath` of the machine and calls that. You can still install by hand, see `poimen-server stdio` in the [protocol](https://github.com/GravionLabs/poimen/blob/main/docs/protocol.md) ([ADR 0008](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0008-remote-machines-over-ssh.md), [ADR 0013](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0013-install-poimen-server-on-a-machine-from-the-app.md)). [Hooks](#agent-hooks) are a separate step.

## Agent hooks

Agents report *working*, *blocked* and *done* only with the hooks installed on the machine. The machine's check (on the machines page, or *Check* in the sidebar) shows the command for each agent with missing hooks; copy it and run it in a terminal on the machine. It is `poimen integration install claude` (or `copilot`).

This works on Linux (x86_64 and aarch64) and on a Mac with Apple Silicon (`aarch64-apple-darwin`); an Intel Mac is refused. If the release of your app's version has no archive for the machine, the install stops before anything is sent.

## What works

The spaces of a machine appear in the sidebar. Their agents count in attention, the dock badge, notifications and sounds. You can rename, close, split, start agents and send prompts on them, run **Start task** there, and clean up merged tasks. An image pasted or dropped on a remote terminal (png, jpeg, gif or webp, at most 20 MiB) is sent to the machine and its path there is typed; the machine's server removes it after 24 hours. Runs of a machine show in the Runs view. When the machine is offline its last state stays visible, dimmed, and actions say why they are disabled. A drop closes poimen's connections only, never a remote terminal.

## Reach a machine from a phone

A phone does not use ssh: it reaches a machine through a relay you host, and each machine connects to the relay and pairs the phone by itself. See [Phone and relay](/guide/phone) to run the relay, connect a machine, pair a phone and revoke a lost one on every machine.
