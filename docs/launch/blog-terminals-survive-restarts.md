# Terminals that survive restarts: how poimen keeps agent sessions alive

> Draft for the owner (#2022).
> Not published; the owner edits it and publishes it with the launch (#2025).
> Every technical statement links the ADR or source file it rests on.
> Links point at `main`; check them once more before publishing.

I run many coding agents at once, some of them for hours.
For a long time the weakest part of that setup was not the agents.
It was the thing holding their terminals.

## The problem: agent sessions die with whatever holds the PTY

A terminal session is a process attached to a pseudo-terminal (PTY).
Whoever holds the PTY's master side keeps the session alive.
When that holder exits, the shell gets a hangup, the agent inside it dies, and with it the context it built up over the last two hours.

poimen started as a GUI on top of another terminal multiplexer, and then grew its own backend, `poimen-server`, a per-user daemon that owns the PTYs so that closing the app does not end anything ([ADR 0003](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0003-own-terminal-backend-without-herdr.md)).
That solved the first half.
Closing the window, or the app crashing, only closes a view; the server and its terminals keep running.

But the server itself had to be updated.
In the first versions, a restarted server started with no terminals: they were not persisted, and every shell and agent ended with the old process ([ADR 0009, Context](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md#context)).
The app offered a confirmed restart of an outdated server, and whoever confirmed it lost every running session.
So every server release that fixed something forced a choice: keep running the old server, or lose your work.
For a tool whose whole point is to keep agents running, that was the wrong trade.

## Why you cannot just "save and restore" a terminal

A running process cannot be serialized and brought back.
You can restore layout, names, working directory and scrollback, but not the agent that was halfway through a refactoring.
What survives is a process whose PTY master is still held open by someone.
So the real question is: who holds it?

On Unix there are tricks.
The master is a file descriptor; it can be inherited across `exec`, or passed to another process over a Unix socket with `SCM_RIGHTS`.
On Windows there is no such trick.
ConPTY's `HPCON` is not a kernel handle that `DuplicateHandle` can move; it is bound to its owner, and when the owner ends without a holder, the console ends and its processes get a close signal ([ADR 0009, Context](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md#context)).
We wanted one design for Windows, macOS and Linux, so the `exec` trick and descriptor passing were rejected ([ADR 0009, Alternatives](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md#alternatives)).

Windows decided it: something has to own the ConPTY for its whole life, and that something must not be the process we update often.

## The design: one small host per terminal

Terminal ownership moved out of the server into a small, stable process, `poimen-pty-host`, one per terminal ([ADR 0009, Decision](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md#decision)).

```
  poimen app          poimen (TUI/CLI)        an agent's MCP client
      │                     │                        │
      └──────── NDJSON over one local socket ────────┘
                            │
                            ▼
                ┌───────────────────────┐      server.json
                │     poimen-server     │ ───► (terminal list: endpoint,
                │ grid, controllers,    │       last seq, size, agent
                │ agent status, tokens  │       status, tokens)
                └───┬───────┬───────┬───┘
     NDJSON, one    │       │       │     replaced on update or crash;
     endpoint each  ▼       ▼       ▼     the hosts below stay
              ┌────────┐┌────────┐┌────────┐
              │pty-host││pty-host││pty-host│  PTY + 1 MiB output ring
              └───┬────┘└───┬────┘└───┬────┘
                  ▼         ▼         ▼
                claude     zsh      copilot
```

A host creates the PTY (through `portable-pty`, ConPTY on Windows), spawns the child and owns both until the child exits.
It does nothing else: no spaces, no agent status, no terminal emulation, no tokens ([`docs/protocol.md`, Host protocol](https://github.com/GravionLabs/poimen/blob/main/docs/protocol.md#host-protocol)).
It never interprets output; it forwards and buffers bytes.
The whole crate is about 1,250 lines of Rust ([`poimen-pty-host/src`](https://github.com/GravionLabs/poimen/tree/main/src-tauri/crates/poimen-pty-host/src)), and it is kept small on purpose, because it is the part that is not updated with the server.

The server became a client of its hosts.
It keeps everything interesting: the emulator grid, the controller rules, agent status and tokens, and the protocol the app and console speak ([ADR 0009, Decision](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md#decision)).

### The host protocol

Each host listens on its own local endpoint: a Unix socket with mode 0600, or a named pipe with an owner-only DACL on Windows ([Host protocol](https://github.com/GravionLabs/poimen/blob/main/docs/protocol.md#host-protocol)).
It speaks NDJSON, one JSON object per line, like the server's own protocol ([Transport](https://github.com/GravionLabs/poimen/blob/main/docs/protocol.md#transport)).
The message set is deliberately tiny ([`poimen-protocol/src/host.rs`](https://github.com/GravionLabs/poimen/blob/main/src-tauri/crates/poimen-protocol/src/host.rs)):

- the host sends `hello` (host protocol version, pid, child pid, size, latest `seq`), `output` (base64 bytes with a sequence number), `gap`, `exit` and `replaced`;
- the client sends `attach` with a `since`, `input`, `resize` and `kill`.

Every output record has a `seq` that starts at 1 and is never reset while the host runs.
The host keeps a ring of recent output: at most 1 MiB and 16,384 records by default ([`host.rs`, `DEFAULT_RING_BYTES`, `MAX_RING_RECORDS`](https://github.com/GravionLabs/poimen/blob/main/src-tauri/crates/poimen-protocol/src/host.rs); [`ring.rs`](https://github.com/GravionLabs/poimen/blob/main/src-tauri/crates/poimen-pty-host/src/ring.rs)).
A client that attaches with `since: 17` gets a `gap` if the ring has already moved past record 18, then the records after 17, then live output.
That one number is what makes a handover exact.

The host protocol may only change in a backwards compatible way: a host is not updated with the server, so a new server must speak every host version it can meet ([Host protocol, Compatibility](https://github.com/GravionLabs/poimen/blob/main/docs/protocol.md#host-protocol)).
Unknown fields are ignored and an unknown `type` is skipped on both sides.
A CI job checks every release against the previous stable tag, including that the new server adopts the old release's hosts ([`compatibility.md`](https://github.com/GravionLabs/poimen/blob/main/docs/agents/backend-and-server/compatibility.md), [`tests/previous_release.rs`](https://github.com/GravionLabs/poimen/blob/main/src-tauri/crates/poimen-server/tests/previous_release.rs)).

### Adoption after a restart

The server writes its list of terminals to `server.json` on every change that matters: id, space, host endpoint, the `seq` of the last output it read, size, agent status and tokens ([Persistence](https://github.com/GravionLabs/poimen/blob/main/docs/protocol.md#persistence)).
The file is written atomically (temp file, then rename), so a crash loses at most the last change.

When a server starts, it adopts the listed terminals before it serves anyone ([`adopt.rs`](https://github.com/GravionLabs/poimen/blob/main/src-tauri/crates/poimen-server/src/adopt.rs)).
It connects to every host at once, reads its `hello`, and attaches.
The grid is rebuilt from the ring.
Records up to the `hello`'s `seq` are a replay: they go into the grid, but terminal queries in them (cursor position, colors) are not answered a second time, which would otherwise type garbage into the shell.
If the ring had moved on, the grid gets one marker line, `[poimen: earlier output lost, <n> records left the host's buffer]` ([Persistence](https://github.com/GravionLabs/poimen/blob/main/docs/protocol.md#persistence)).
Each terminal keeps its id, so tabs, splits and open editor tabs still point to it.

A crash is the same path as an update: the hosts survive, and the next server adopts them ([ADR 0009, Decision](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md#decision)).

### Snapshots for clients

Clients never talk to hosts.
The server keeps a headless `alacritty_terminal` grid per terminal, and `terminal.attach` returns a snapshot, a byte stream that restores screen, scrollback, cursor, modes, kitty keyboard flags and OSC 8 links in a fresh xterm.js, followed by raw output from the next `seq` ([Attach](https://github.com/GravionLabs/poimen/blob/main/docs/protocol.md#attach)).
Snapshot and stream start are handed over under one lock per terminal, so no byte is lost or repeated, also when a client reconnects after the server under it was replaced.

### The history log

The ring covers a server restart.
It does not cover a reboot.
Since [ADR 0015](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0015-terminal-history-log-on-disk.md) the server also appends each terminal's output and resizes to a log on disk, with checkpoints of the serialized grid every 1 MiB of output ([`history.rs`](https://github.com/GravionLabs/poimen/blob/main/src-tauri/crates/poimen-server/src/history.rs)).
After adoption the grid is rebuilt from the newest valid checkpoint and the records after it, and the host's ring is only read after the `seq` the log covers.
After a reboot, the hosts are gone, but a terminal whose log rebuilds comes back as a read-only ended terminal you can still read and resume ([`history.md`](https://github.com/GravionLabs/poimen/blob/main/docs/agents/backend-and-server/history.md)).
The log is on by default, has per-terminal and total caps, and is written with owner-only permissions, without redaction ([ADR 0015, Privacy](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0015-terminal-history-log-on-disk.md#privacy)).

## What it costs

Nothing here is free.

- **More processes.**
  One host per terminal.
  We chose that over one host for all terminals, because a single host crash would end every terminal and a host could not be restarted per terminal ([ADR 0009, Alternatives](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md#alternatives)).
- **A second protocol with a compatibility duty.**
  The host cannot be fixed by shipping a new server.
  A fix to the host applies to terminals started after the update ([ADR 0009, Decision, Scope](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md#decision)).
- **One more local hop for every byte.**
  Output travels as base64 inside JSON lines on both hops.
  On one 16-core Linux machine, a 100 MiB flood moves at 17.6 to 18.3 MiB/s over the Unix socket, with the host using 0.6 to 0.7 s of CPU and the server 7.7 to 8.2 s per 100 MiB ([`pty-byte-path.md`](https://github.com/GravionLabs/poimen/blob/main/docs/agents/backend-and-server/pty-byte-path.md), [`scripts/pty-flood-bench.sh`](https://github.com/GravionLabs/poimen/blob/main/scripts/pty-flood-bench.sh)).
  The codec is about 5 percent of host and server CPU together, and an agent session prints far less than that, so binary frames were a no-go.
- **A bounded memory of the past.**
  A server that is down for long loses what scrolled past the host's 1 MiB ring; the history log fills that only for what it already wrote ([ADR 0009, Consequences](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md#consequences), [ADR 0015, Who writes](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0015-terminal-history-log-on-disk.md#who-writes)).
- **One last lost session.**
  The first update to the version with hosts still ended terminals, once ([ADR 0009, Decision, Migration](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md#decision)).

## What we learned

**Test the platform claim, do not read it.**
`ReleasePseudoConsole` on recent Windows lets a pseudoconsole outlive its owner, which looked like it might make the host unnecessary.
It does not: resizing still needs the owner's `HPCON`, and Windows 10 lacks the call ([ADR 0009, Windows check](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md#windows-check-2026-11-09)).
So we wrote a test that runs on `windows-latest` in CI: a child keeps printing into the ring while no client is connected, a second client sees the same child and the records it missed, and killing the host takes the child with it ([`tests/host.rs`](https://github.com/GravionLabs/poimen/blob/main/src-tauri/crates/poimen-pty-host/tests/host.rs)).

**A host that answers no query must not be asked one.**
The first Windows run hung: the ConPTY was created with `PSEUDOCONSOLE_INHERIT_CURSOR`, so conhost asked for the cursor position at start and held the child back until a reply the host never sends.
The host now creates its ConPTY without that flag ([`vendor/portable-pty/POIMEN.md`](https://github.com/GravionLabs/poimen/blob/main/src-tauri/vendor/portable-pty/POIMEN.md)).

**Surviving the server is not surviving the desktop.**
On Linux, GNOME starts the app in a transient systemd scope and kills its whole cgroup on logout; a new process group does not escape that.
The server and its hosts now start in a scope of their own through `systemd-run --user --scope`, and the rule is: server and hosts must never share the app's cgroup ([Lifecycle](https://github.com/GravionLabs/poimen/blob/main/docs/protocol.md#lifecycle), [`systemd_scope.rs`](https://github.com/GravionLabs/poimen/blob/main/src-tauri/src/poimen_server/systemd_scope.rs)).

**Backpressure beats buffering.**
The host once dropped a client whose queue was full, and the reattach replayed only the 1 MiB ring, so a large flood left a hole.
Now the host keeps a backlog and stops reading the PTY until the client catches up, while input, resize and kill go on, so a flood waits like a program on a slow terminal and loses nothing ([`pty-byte-path.md`, Backpressure](https://github.com/GravionLabs/poimen/blob/main/docs/agents/backend-and-server/pty-byte-path.md#backpressure)).

**When nothing is lost, do not ask.**
Once terminals survived, the confirmation before a server restart was mostly noise.
An outdated local server is now restarted without asking when every terminal reports `survives_restart` and nothing else live (a write grant, a subscriber, a prompt draft) would be lost ([ADR 0009, Amendment](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md#amendment-1293)).

**Ending a terminal is harder than keeping it.**
On `kill`, an orphan timeout or the child's exit, the host ends the whole process tree: on Unix every process in the child's session, with SIGHUP and then SIGKILL; on Windows a job object.
That Unix code is the crate's only `unsafe` ([`tree.rs`](https://github.com/GravionLabs/poimen/blob/main/src-tauri/crates/poimen-pty-host/src/tree.rs), [`pty-host.md`](https://github.com/GravionLabs/poimen/blob/main/docs/agents/backend-and-server/pty-host.md)).
A host with no server for 24 hours ends its child and itself, so nothing lingers forever ([`DEFAULT_ORPHAN_TIMEOUT_MS`](https://github.com/GravionLabs/poimen/blob/main/src-tauri/crates/poimen-protocol/src/host.rs)).

## The rest of poimen, briefly

The PTY host is the foundation; poimen is what you build on it when you run many agents at once.

- **A desktop app and a console client on one server.**
  The Tauri app shows spaces, tabs and splits with a status sidebar; `poimen` in a terminal is a TUI and CLI over the same server, and `poimen attach` observes or controls any terminal ([ADR 0006](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0006-poimen-console-with-herdr-scope.md)).
- **Agent status from hooks, not screen scraping.**
  Claude Code, Copilot CLI and other harnesses report their status through their own hooks; the server never reads the screen ([ADR 0003](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0003-own-terminal-backend-without-herdr.md), [Agent status](https://github.com/GravionLabs/poimen/blob/main/docs/protocol.md#agent-status)).
- **Agents that start agents.**
  An MCP server lets an agent session list, start and wait for other sessions ([ADR 0012](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0012-mcp-server-for-agent-sessions.md)), workers can run in their own git worktrees, and poimen removes those worktrees once their work is over and nothing would be lost ([ADR 0027](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0027-remove-the-worktrees-of-finished-workers.md)).
- **Remote machines.**
  The same server runs on another machine and the app reaches it over SSH ([ADR 0008](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0008-remote-machines-over-ssh.md)).

## Links

- Source: <https://github.com/GravionLabs/poimen>
- Site and guide: <https://gravionlabs.github.io/poimen/>
- The decision: [ADR 0009, Terminal ownership in a stable PTY host](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md)
- The history log: [ADR 0015](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0015-terminal-history-log-on-disk.md)
- The protocols: [`docs/protocol.md`](https://github.com/GravionLabs/poimen/blob/main/docs/protocol.md)
