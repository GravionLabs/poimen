# ADR 0035: Windows as a remote machine

- Status: Rejected
- Date: 2026-12-07
- Issues: #1383, Feature #958
- Rejected because: Windows is not needed as an ssh target (owner decision 2026-12-08, #1874, #1875). What was built of it is removed; no release contained it. The text below is kept as the record.
- Builds on: [ADR 0009](0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md)
- Would have amended: [ADR 0008](0008-remote-machines-over-ssh.md) (remote platforms, repositories and worktrees), [ADR 0013](0013-install-poimen-server-on-a-machine-from-the-app.md) (install targets, probe, install directory)

## Context

ADR 0008 and ADR 0013 name Linux as the only remote platform. Windows has OpenSSH Server as an optional feature, and `poimen-server` already runs on Windows as the app's local server: a named pipe, ConPTY in `poimen-pty-host`, PowerShell as the default shell of a terminal. What is missing is a decision on how poimen reaches such a machine: how it tells that it is Windows, which shell runs the commands, where the binaries go and what paths look like there.

Three facts of Windows differ from Linux. The command of `ssh <target> <command>` runs in the `DefaultShell` of the OpenSSH server, which is `cmd.exe` unless somebody changed it. A running executable cannot be replaced by a move over it. Paths have drive letters and `\`, compare without case, and the app that reads them may run on macOS or Linux.

## Decision

A Windows machine with OpenSSH Server is a remote machine. Transport (`ssh -T -o BatchMode=yes ... poimen-server stdio`), version check, credentials and the confirmation rules of ADR 0008 and ADR 0013 apply unchanged, except for what follows.

### Targets

- **x86_64 only** (`x86_64-pc-windows-msvc`), on Windows 10 1809, Windows Server 2019 or later (ConPTY, OpenSSH Server and `tar.exe`).
- **arm64 is not a target.** There is no arm64 build, and poimen does not install the x86_64 one to run under emulation. An arm64 machine is refused with a text that names the architecture.
- **WSL is covered by the Linux path** and is no separate target. A distribution reached over ssh (its own sshd, or a Windows sshd whose `DefaultShell` starts it) answers `uname -sm` with `Linux` and is a Linux machine in every respect.

### Shells

- The `DefaultShell` of the OpenSSH server must be **Windows PowerShell 5.1 or PowerShell 7** (or later). Both are detected and supported. Every command poimen sends is written in the syntax of 5.1 (no `&&`, no `||`, no ternary), so one text runs on both.
- **`cmd` is refused** with a clear error, and so is any other shell on a Windows host (Git Bash, MSYS, Cygwin). The error names the shell found and the shells accepted, and shows the command that sets `DefaultShell` (`New-ItemProperty -Path HKLM:\SOFTWARE\OpenSSH -Name DefaultShell ...`) to copy. It needs an elevated shell; the user runs it, poimen never does.
- This is the shell of the ssh connection only. Terminals keep the rule of `terminal.create` (`pwsh.exe`, else `powershell.exe`, else `%COMSPEC%`), and a user may run `cmd` in one.

### Detection over ssh

- One read-only probe that `sh`, `cmd` and PowerShell all accept: `echo $PSVersionTable.PSVersion.Major; echo %OS%`.
  - The first line is a number: PowerShell of that major version. `5` and `7` or higher are accepted, anything else is refused.
  - The output contains `Windows_NT`: `cmd`, refused.
  - Otherwise a POSIX shell: `uname -sm` decides as in ADR 0013. `Linux` is the Linux path; `MINGW*`, `MSYS*` and `CYGWIN*` are a Windows host with an unsupported shell.
- PowerShell gets a second read-only command for the system and the native architecture: `$env:OS` must be `Windows_NT`, and `PROCESSOR_ARCHITECTURE` under `HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment` must be `AMD64` (the registry value is not changed by an emulated process).
- poimen probes a machine whose entry records no platform before its first connection, and again after a failed one. It records the result as `os` (`linux` or `windows`) in the machine's entry of `machines[]`. A refused machine shows the error, gets no further requests and is probed again only on demand, as an `incompatible` one.

### Install directory and install

- The release gets `poimen-server-<version>-x86_64-pc-windows-msvc.tar.gz` with `poimen-server.exe`, `poimen-pty-host.exe` and the console `poimen.exe` (`-rc` names on rc), covered by `SHA256SUMS` and linked against the static C runtime, so the machine needs no redistributable.
- The install directory is in the user profile: `%LOCALAPPDATA%\poimen-server\machine\<version>\` (`poimen-server-rc` on rc). It is not the `bin\<version>\` of a local app on that machine, whose cleanup removes other versions.
- A text file `%LOCALAPPDATA%\poimen-server\machine\current` names the installed version. The connection command of a Windows machine reads it and runs `poimen-server.exe stdio` from that version's directory. `serverPath` and the `PATH` of the machine are not used.
- An install writes into a new directory and overwrites no running file: the app streams the verified archive over ssh stdin into a staging directory (read as bytes, never through a PowerShell pipeline), checks its SHA-256 there with `Get-FileHash`, unpacks it with `tar.exe`, runs `--version` of every binary, moves the directory to its version name and only then replaces `current`. A failure removes the staging directory and leaves `current` as it was. An install removes version directories that nothing runs from, never the current one.
- As in ADR 0013: only after a confirmation that shows these commands, no administrator rights, nothing outside the user profile, no change of `PATH`, registry, profile or services, no process stopped.

### Terminals

- Terminals run in **ConPTY through `poimen-pty-host`**, one host per terminal, as ADR 0009 describes for Windows.
- A server and its hosts must outlive the ssh session that started them. OpenSSH on Windows may end the processes of a session with it, so `poimen-server stdio` starts the server outside the session's job object (`CREATE_BREAKAWAY_FROM_JOB`, as the app does). The implementation PBI for ConPTY over ssh checks on a Windows machine, with both PowerShell versions, that terminals survive a disconnect and that `DefaultShell` passes the bytes of `stdio` unchanged. When either fails, that PBI amends this ADR before Windows is offered; poimen does not ship a Windows machine whose terminals end with the connection. (#1613: the Windows CI runner checks both with PowerShell 5.1 and 7 in a job object, `poimen-server/tests/stdio_windows.rs`; the check with a real OpenSSH server is item W-R-1 of [manual-acceptance.md](../manual-acceptance.md) and is still open. A start the job refuses fails instead of running inside it.)

### Paths and task worktrees

- A path of a machine belongs to that machine. It travels and is stored as the machine reports it, and the app never splits, joins or normalizes it with the rules of its own system (`std::path` on macOS or Linux does not know `\`). Code that must do so uses the machine's `os`; the server on the machine does the rest.
- On a Windows machine both `\` and `/` are accepted as input, and `\` is written. Two paths are the same without regard to case and separator.
- `reposDir` keeps its default `~/Source/{owner}/{repo}`; `~` is `%USERPROFILE%`. A value must be under `~` or start with a drive letter. UNC paths are refused: an ssh session with a key has no credentials for a network share.
- Task worktrees follow `tasks.worktreeDir` relative to the clone, as everywhere (also the task folders of [ADR 0029](0029-multi-repo-task-spaces-and-repository-groups.md)). A `/` in the setting is a separator. A character or name Windows does not allow in a directory (`<>:"|?*`, a trailing dot or space, `CON`, `NUL` and the like) is replaced in a directory name that poimen builds from a placeholder; the branch name is not changed.
- poimen does not change the git configuration of the machine (`core.longpaths` included); git's own message is shown. A worktree that Windows cannot remove because a process still uses it stays, as in [ADR 0027](0027-remove-the-worktrees-of-finished-workers.md): nothing is forced.

## Alternatives

- **Support `cmd` as well.** It is the default, so users would not have to change the machine. It needs a second quoting dialect for every probe and install command. Rejected (decided 2026-12-03).
- **Start `powershell -EncodedCommand` from any `DefaultShell`.** Works under `cmd` too, but the confirmation could not show readable commands, and the connection would still pass through `cmd`. Rejected.
- **Install into one fixed directory and rename the running executables away.** Keeps one path, but a failed step leaves a mix of versions and the renamed files pile up. Rejected for version directories.
- **WSL as its own target, started from the Windows side.** A second way to the same Linux server. Rejected.

## Consequences

- A user of a Windows machine sets `DefaultShell` once, with administrator rights, before poimen can use it.
- The release gains a Windows server archive; Windows on arm64 needs a new decision.
- `machines[]` entries gain `os`; existing entries are probed once.
- Windows gives an administrator's ssh session an elevated token. A server started over ssh by such a user is elevated, and a poimen app started normally on that machine refuses to use it (`docs/protocol.md`, Lifecycle).
- Implementation follows in later PBIs: release archive and install; ConPTY over ssh, paths and worktrees; hooks on the machine and docs. This ADR changes no code. Agent scripts on a Windows machine are not decided here.
