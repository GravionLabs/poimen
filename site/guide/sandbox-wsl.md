---
title: Agent sandbox on Windows through WSL
---

> **Experimental, and not in every release yet.** The [agent sandbox](/guide/sandbox) does not run on Windows itself, and **Settings > Sandbox > Setup** says so. You can still sandbox agents from the Windows app: run them in a WSL 2 distribution that poimen uses as a [remote machine](/guide/remote-machines). **This setup has not been tried end to end on Windows yet.** What this page says about the Linux side comes from poimen's code; the Windows steps are WSL's own (marked as such), so check them against Microsoft's WSL documentation.

To poimen, a WSL distribution reached over ssh is a Linux machine in every respect. The sandbox profiles there work as on Linux, and in WSL they also keep agents away from Windows.

<Screenshot src="settings-sandbox-dark.png" light="settings-sandbox-light.png" alt="Settings, Sandbox, Setup: the srt state of this computer and of each machine, and the sandbox checks of this computer" caption="Settings > Sandbox > Setup: on Windows, sandbox the agents of a machine such as a WSL distribution (demo data)." />

## What the sandbox hides in WSL

In WSL, a profile other than `none` hides, on top of what it [hides on Linux](/guide/sandbox#the-profiles):

- `/mnt` and every other place a Windows drive is mounted (poimen reads the mounts, so an `[automount] root` of your own or an `fstab` entry is covered too),
- the interop sockets (`/run/WSL`) and the interop handler (`/init`),
- the variable `WSL_INTEROP`, which is unset inside.

So a sandboxed agent cannot read or write your Windows files and cannot start Windows programs (`cmd.exe`, `powershell.exe`, `op.exe`, `git-credential-manager.exe`). Interop stays on for your own shells in the distribution. Hiding `/mnt` also hides `/mnt/wslg`: graphical Linux programs do not start in the sandbox.

## Set it up

1. **WSL 2 and a distribution** (Windows side, WSL's own): install WSL and a distribution such as Ubuntu (`wsl --install`). The sandbox uses Linux user namespaces through bubblewrap, so use WSL 2.
2. **An ssh server in the distribution**: install and start one (`sudo apt install openssh-server`), and give it your public key (key-based login, as for [every machine](/guide/remote-machines#add-a-machine)). How Windows reaches it depends on your WSL network settings (WSL's own, not tried with poimen): with the default settings a port of the distribution is usually reachable on `localhost`. Add a `Host` entry to `~/.ssh/config` on Windows and check that `ssh -T -o BatchMode=yes <host> true` works from a Windows terminal.
3. **The machine in poimen**: add it to `machines` in your settings (`{ "name": "wsl", "ssh": "<host>" }`) and **Install** the server from the machines page. See [Remote machines](/guide/remote-machines).
4. **The sandbox in the distribution**: install `bubblewrap`, `socat` and `ripgrep` there (see [Linux dependencies](/guide/sandbox#linux-dependencies)), then **Set up sandbox** on the machine's row under **Settings > Sandbox > Setup**, or run `poimen sandbox setup` in the distribution.
5. **A profile**: choose it under **Settings > Sandbox > Profiles** as usual. The app on Windows passes its default profile and hosts to the agents it starts on the machine.
6. **Check it**: run `poimen doctor` in a terminal of the distribution (the install from the app copies the console along when the release archive holds it). It has two checks for WSL, see below.

## Keep repositories on the Linux file system

Clone repositories into your Linux home (the machine's `reposDir`, `~/Source/{owner}/{repo}` by default), not to `/mnt/c`. The sandbox hides every Windows drive, so an agent cannot work in a repository there, and git on a Windows drive is slow. poimen refuses to start a sandboxed agent whose worktree, account folder or package cache lies on a Windows drive and names the folder.

To open such a repository with a Windows program, use its path under `\\wsl$\<distribution>\` (WSL's own, not tried with poimen).

## Credentials and 1Password

1Password and other Windows tools stay outside the sandbox. In your own shells in the distribution, Windows programs still start through interop, so `op.exe`, the 1Password ssh agent through `ssh.exe`, or a relay such as `npiperelay` behind `socat` keep working for you (WSL's own and 1Password's, not tried with poimen). Inside the sandbox none of them does:

- Windows programs do not start, so neither `op.exe` nor `ssh.exe` nor a credential helper that is a Windows program (such as Git Credential Manager of Git for Windows).
- The socket that `SSH_AUTH_SOCK` names is hidden, like `~/.ssh`. A relay socket that `SSH_AUTH_SOCK` does not name stays reachable, as every other local socket on Linux: keep it in `~/.ssh` or point `SSH_AUTH_SOCK` to it.

Push over HTTPS, with a credential helper that runs in Linux, for example `gh auth setup-git` with the Linux `gh`. As on Linux, the agent can then do on your git host what those credentials allow (see [What the sandbox does not cover](/guide/sandbox#what-the-sandbox-does-not-cover)).

## Why Windows TLS does not matter here

Sandboxed on native Windows, tools on the Windows TLS stack (Schannel) fail: `cargo`, `dotnet restore` and NuGet, PowerShell web calls, `winget`. In WSL the agent and its builds are Linux programs with their own TLS libraries, and Windows programs do not start in the sandbox at all, so none of this applies.

## The WSL checks of `poimen doctor`

In a WSL distribution `poimen doctor` runs two more checks (see [poimen doctor](/guide/console)):

| Check                 | Ok when                                                                                                                      | A warning means                                                                                                                         |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| `sandbox-wsl-interop` | A test run in the sandbox cannot start `cmd.exe`, or interop is off for the distribution                                     | The test run started `cmd.exe`, was not run (fix the sandbox checks above it first, or no `cmd.exe` was found), or failed: run it again |
| `sandbox-wsl-repos`   | No space directory lies on a Windows drive or elsewhere under `/mnt`, or the default profile in the distribution is `none`   | A sandboxed agent cannot reach the listed space directories: clone them into your Linux home                                            |

`sandbox-wsl-repos` reads the default profile from the settings file in the distribution, not from the app on Windows: when you set a profile only in the app, the check still treats the sandbox as off.

## When something goes wrong

| What you see                                                     | What to do                                                                                                                                                                             |
| ---------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The agent does not start: "… is on a Windows drive, which the sandbox hides in WSL" | Move the folder into the Linux file system: clone the repository into your Linux home, or set the cache variable (such as `CARGO_HOME`) to a Linux folder                  |
| `sandbox-wsl-interop` says a test run started `cmd.exe`          | Turn interop off for the distribution (`[interop] enabled=false` in `/etc/wsl.conf`), then run `wsl --shutdown` in Windows. This also stops `op.exe` and `ssh.exe` in your own shells |
| `sandbox-wsl-interop` says it was not tested                     | Fix the sandbox checks above it (`srt`, `bubblewrap`, `socat`, `ripgrep`), then run `poimen doctor` again                                                                              |
| `git push` or `gh` fails in the sandbox                          | Use an HTTPS remote and a Linux credential helper, not one of Windows                                                                                                                  |
| A graphical program does not start in the sandbox                | WSLg lives under `/mnt/wslg`, which the sandbox hides; use `none` for this mode                                                                                                        |
| The machine stays *offline*                                      | Check `ssh -T -o BatchMode=yes <host> true` from a Windows terminal, and that the ssh server in the distribution runs                                                                   |
