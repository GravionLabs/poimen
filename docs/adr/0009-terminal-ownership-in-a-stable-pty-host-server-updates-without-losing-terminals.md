# ADR 0009: Terminal ownership in a stable PTY host, server updates without losing terminals

- Status: Accepted
- Date: 2026-11-08
- Builds on: [ADR 0003](0003-own-terminal-backend-without-herdr.md), [ADR 0006](0006-poimen-console-with-herdr-scope.md)
- Amended: 2026-12-05 (#1293, automatic restart of an outdated server); 2026-12-27 (#2516, a crashed server is started again)

## Context

`poimen-server` owns the PTYs of all terminals and keeps them when the app closes or updates (`docs/updater.md`). It does not keep them when the server itself is replaced: terminals are not persisted (`docs/protocol.md`), a restarted server starts without terminals, and every shell and agent in them ends. Since 0.13.0 the app offers a confirmed restart of an outdated server (#500). Whoever confirms it loses all running sessions, including a deliver loop. So a server release that fixes something forces a choice between running an outdated server and losing work.

A running process cannot be saved and restored. What survives is a process whose PTY master is still held open by someone. That is a question of who holds it:

- Unix: the master is a file descriptor. It can be inherited across `exec` or passed to another process with `SCM_RIGHTS`.
- Windows: ConPTY's `HPCON` is not a kernel handle that `DuplicateHandle` can move to another process. It is bound to its owner, and when the owner ends without a holder the console ends and the attached processes get a close signal. The pipes can be duplicated, the console cannot.

Windows therefore needs a process that owns the ConPTY for its whole life, and it should not be the process that is updated often. The per-version copies (`%LOCALAPPDATA%\poimen-server\bin\<version>\`, the Linux AppImage staging) already let an old process run while the installed file is replaced.

## Decision

Terminal ownership moves out of `poimen-server` into a small, stable process, `poimen-pty-host`. The server becomes a client of the hosts. The design is the same on all platforms.

- **One host per terminal.** A host creates the PTY (`portable-pty`, ConPTY on Windows through the vendored copy), spawns the child, and owns both until the child exits. It does nothing else: no spaces, no agent status, no terminal emulation, no tokens.
- **Host protocol.** A local endpoint per host (Unix socket, Windows named pipe, owner-only like the server's) with a versioned, minimal protocol: `hello` (host protocol version, child pid), `input`, `resize`, `output` stream with sequence numbers, `exit` (code), `kill`. The host keeps a bounded ring of recent output, so a reconnecting server can catch up. The host protocol changes only in a backwards compatible way, and a new server must speak every host version it can meet.
- **The server is a client.** It keeps the emulator grid, the controller rules, agent status, tokens and the `terminal.attach` protocol for the app and console as today (`docs/protocol.md` is unchanged for clients). It reads the host's output, feeds the grid and answers terminal queries as it does now.
- **Server update.** The old server writes the list of its terminals (id, space, name, host endpoint, size, controller-relevant state) to `server.json` next to the spaces, and ends. The hosts and their children keep running. The new server starts, reads the list, reconnects to every host and rebuilds each grid from the host's ring. Clients reattach through `terminal.attach` and their reconnect handling. A host whose endpoint no longer answers is dropped from the list.
- **Crash of the server** is handled the same way: the hosts survive, the next server adopts them.
- **Host lifetime.** A host ends with its child (and a `kill` from the server). An orphaned host with no server for a long, configurable time ends its child and itself. `poimen-pty-host` ships next to `poimen-server` and runs from a per-version copy where an installed binary cannot be replaced (Windows, AppImage), as the server does now. Copies of other versions are removed when no host runs from them.
- **Migration.** A server from before this ADR owns its terminals itself. The first update to the version with hosts still ends them, once. From then on updates keep terminals. The new server starts new terminals in hosts only.
- **Scope.** The host process is not an update target in the normal flow. A fix to it applies to terminals started after the update. The app shows which hosts run an older host version, with a per-terminal restart the user chooses.

## Consequences

- Updating or crashing the server no longer ends terminals, on Windows, macOS and Linux with one mechanism. The confirmed restart (#500) becomes harmless instead of destructive.
- No platform-specific descriptor passing and no `exec` trick; the Windows ConPTY limit is respected.
- More processes (one small host per terminal) and a second protocol with a compatibility duty. The host must stay small and conservative, since it is the part that is not updated with the server.
- Output now crosses one more local hop. The host keeps only a bounded ring, so a server that is down for long loses what scrolled past it; the grid and scrollback of the server are rebuilt from the ring, not from full history.
- Terminal state that the server does not persist today (agent status, tokens) is saved with the terminal list and restored on adoption; hooks overwrite it as now (decided 2026-11-09, #604). Stale `seq` rules apply as now.
- Tests need a fake host and an adoption test per platform; tests never start or stop a real session.
- The first update to this version ends terminals, once.

## Windows check (2026-11-09)

`ReleasePseudoConsole` (Windows 11 24H2 and Windows Server 2025) lets a pseudoconsole outlive its owner until its last client disconnects. It does not remove the need for a host: `ResizePseudoConsole` still needs the owner's `HPCON`, and Windows 10 does not have the call. The documentation does not say what happens when an owner ends without releasing; #602 checks it with a test on `windows-latest` and records the result here.

The check (#602, 2026-11-11) is `the_child_outlives_its_clients_but_not_its_host` in `src-tauri/crates/poimen-pty-host/tests/host.rs`. It runs in the CI `windows` job on `windows-latest` (and on Linux and macOS in the other jobs) and checks:

- A host runs `ping -n 600 127.0.0.1` in its ConPTY (never released). Its client attaches, reads output and disconnects. Three seconds later the child still runs (`tasklist`), and a second client sees the same `child_pid` in `hello`, a `seq` past the one the first client saw (the child kept printing into the ring while no client was connected) and the records after it without a `gap`.
- The host is then killed with `TerminateProcess` (`Child::kill`), so it cannot close the pseudoconsole itself. The test expects the child to end within 30 s, as the console of an owner that is gone ends and its processes get a close signal, and fails with the child's pid otherwise.

Observed result (CI `windows` job on `windows-latest`, 2026-11-11, [run 42981307365](https://github.com/GravionLabs/poimen/actions/runs/42981307365/job/130392164144), commit `e3a5810`): the test passes. The child of the ConPTY kept running while its client was disconnected for three seconds and kept printing into the ring; the second client saw the same `child_pid`, a later `seq` and the records after the first client's without a `gap`. After the host was killed with `TerminateProcess` the child ended within the test's 30 s bound (the whole `tests/host.rs` run, including the three seconds without a client, took 4.56 s): on Windows as on Unix (where the child gets SIGHUP when the master closes) an ended host takes its terminal with it, and only its client may come and go. The first run of the check ([run 42980106897](https://github.com/GravionLabs/poimen/actions/runs/42980106897/job/130388328296)) failed for another reason: the ConPTY was created with `PSEUDOCONSOLE_INHERIT_CURSOR`, so conhost asked for the cursor position at start and held the child back until a reply the host never sends (no output while disconnected, a `cmd.exe /c exit 7` that never exited); the host now creates its ConPTY without that flag (`vendor/portable-pty/POIMEN.md`). The macOS run (local, 2026-11-11) passes.

## Implementation

- #602: the `poimen-pty-host` binary, the host protocol and the output ring (`docs/protocol.md`, "Host protocol").
- #603: `poimen-server` starts every terminal in a host found next to its own binary and reads it as a client (`crates/poimen-server/src/host.rs`); a missing host is an error on `terminal.create`, there is no in-process PTY any more. The sidecar build, `externalBin` and the per-version copies (Windows, AppImage) ship the host next to the server; the cleanup rules of #605 refine that. A server restart still ended the terminals until #604.
- #604: the server writes its terminal list (endpoint, last `seq`, size, agent status with its `seq`, tokens) to `server.json` on every change and before `server.shutdown` with `keep_terminals` (the app's confirmed restart; "Quit poimen and stop server" still ends every terminal), and a new server adopts the hosts at start: the grid is rebuilt from the ring (replayed queries are not answered again, a `gap` is a marker line), a host that does not answer is dropped with its leaf. Clients attach again; the restart confirmation names only terminals without `survives_restart` (`docs/protocol.md`, "Persistence").
- #1231: on Linux with systemd the server (and with it every host, which inherits its cgroup) is started in its own transient scope, `systemd-run --user --scope --collect`, because the desktop stops the app's scope on logout and kills its whole cgroup; a new process group does not help. The cgroup rule: **server and hosts must not be in the cgroup of the app**. Terminals survive a logout when the user manager keeps running (lingering); a reboot ends them. Without systemd or when `systemd-run` fails the start is the plain child (`docs/protocol.md`, Lifecycle).
- #2097: a new host no longer inherits the server's cgroup where the server runs below the user manager; it gets a scope of its own, because `systemd-oomd` kills a whole cgroup.

## Alternatives

- **`exec` of the new binary in the same process (Unix only).** Keeps pid, parent and descriptors, with the state serialized across the `exec`. Simple on Unix, but there is no equivalent on Windows, so it would need a second mechanism there. Rejected for that.
- **Pass the descriptors to a new process with `SCM_RIGHTS`.** Works on Unix, orphans the children and loses exit codes, and does not exist for ConPTY. Rejected.
- **Rolling update with two servers side by side.** The new server runs next to the old one, new terminals go to the new one, old ones stay until they close. No handover and no new process type, but the client must talk to several servers, which touches the `Backend` trait and the app, and old servers stay around indefinitely. Kept as a fallback, not chosen.
- **Save and restore terminals.** Only layout, names, cwd and scrollback can be restored, never the running process. This would not meet the goal.
- **One host for all terminals.** Fewer processes, but one host crash ends every terminal and the host cannot be restarted per terminal. Rejected.

## Amendment (#1293)

The confirmation of a restart is needed only when the restart loses something. When the local server is `outdated` (same protocol, older version) and a restart loses nothing, the app restarts it without the notice and the confirmation (`server.shutdown` with `keep_terminals`, then the bundled server) and says so in a toast. Nothing is lost when, read from the running server just before the restart, every terminal has `survives_restart` (or there is none), no write grant is active and no client other than the app holds an event subscription (an MCP `wait_agent`/`wait_any`, a scripted run, an open TUI, which ends with its connection), and the app holds no prompt draft and no pending grant request or confirmation. Anything of that live keeps the notice and the confirmation as before; nothing restarts by itself then. At most one automatic attempt per app session; a failed restart, or a server still outdated afterwards, shows the notice with the error.

Unchanged: an `incompatible` server (whether an old server reports `survives_restart` reliably is unverified), a newer server than the app's (never restarted by an older app), the server of a machine over SSH, and "Quit poimen and stop server" always need the user. There is no setting to turn the automatic restart off. Persisting what a restart loses (waits, grants, drafts) is out of scope: such state blocks the restart instead. `poimen attach` does not subscribe to events, so the app cannot see it; it ends with its connection (the terminal keeps running) and is attached again by hand. Code: `src-tauri/src/poimen_server/auto_restart.rs`, `src-tauri/src/server_auto_restart.rs`, `src/app/core/server-restart.ts`.

## Amendment (#2516)

The app starts a crashed local server again, without asking, and says so in the notification center with the path of `server.log`; the running hosts are adopted as after any restart. It asks only when the connection to the local server ends after a first connection of this app run; the start of the app stays with `ensure_backend`.

An end is unexpected only when `server.log`, with `server.log.1` before it, has no `server shutting down` line after its last `server started` line. That line is written on every wanted stop ("Quit poimen and stop server", a restart, `server.shutdown` of another client), so none of them is undone. With a log that cannot be read, or without a start line, nothing is started and the sidebar offers **Retry**. The log was chosen because no event tells the clients of a `server.shutdown`, and a socket file that is left behind tells a crash on Unix only (Windows has a named pipe).

A second unexpected end within ten minutes of an automatic start (kept in memory, per app run) is not answered; the sidebar shows the reason and **Retry**, so a server that cannot run does not loop. The start runs under the same lock as every other start of the app; a server that already answers is only connected to. The servers of machines are never started this way. Code: `src-tauri/src/server_recovery.rs`, `src/app/core/server-restart.ts`.
