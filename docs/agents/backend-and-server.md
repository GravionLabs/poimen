# Backend, server and protocol

poimen-server, its protocol, the client and the PTY host.
Read before you touch these areas.
Notes on a change go here, not in `AGENTS.md`.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0003](../adr/0003-own-terminal-backend-without-herdr.md): own backend `poimen-server`, the only one; agent status from hooks.
- [ADR 0006](../adr/0006-poimen-console-with-herdr-scope.md): one `poimen` binary (TUI and CLI), tabs and splits owned by the server, shared code in `poimen-core`.
- [ADR 0009](../adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md): a stable `poimen-pty-host` per terminal; an update or crash of the server keeps terminals.
- [ADR 0014](../adr/0014-hibernate-idle-agents.md): hibernate idle agents, off by default.
- [ADR 0015](../adr/0015-terminal-history-log-on-disk.md): terminal history log on disk.
- [ADR 0016](../adr/0016-poimen-hosts-the-sessions-of-scripted-runs.md): sessions of scripted runs: one `poimen-client` operation, interactive, JSON-line records.
- [ADR 0018](../adr/0018-scoped-write-grant-and-lead-runs-for-orchestration.md): scoped write grant, lead runs and `wait_any`.
- [ADR 0020](../adr/0020-triggered-runs-of-agent-scripts.md): triggered runs of agent scripts, scheduled by `poimen-server`.
- [ADR 0033](../adr/0033-limit-aware-pause-per-harness-account.md): limit-aware pause of agents per harness account.

## Notes

- Backend: `poimen-server` only.
  The herdr backend was removed (#174): no `backend` setting (an old `backend`, `herdr` or `colorSchema: "herdr"` in `config.json` is ignored with a log line by `settings::ignored_herdr_keys`), no `herdr.autoStart`, no `herdr.rs`, `stream.rs` or `watch.rs`.
  Users who leave herdr remove its agent hooks with `herdr integration uninstall` (README "Requirements", site installation page).
- `src-tauri/src/backend.rs`: the `Backend` trait (spaces, terminals, close/rename, split, input, `close_tab`/`rename_tab` (commands `tab_close`/`tab_rename`), `create_space_with_layout` and `apply_layout` (the server builds the layout and answers `LaidOut` created or trust; the default `None` is the fake's), neutral stream records `reset/resized/controller/closed` (output and the snapshot travel as raw bytes, see `commands/terminals.rs::channel_messages`) with `CloseCode::ControllerHeld`, events, `ensure_running`); every command goes through it (`Arc<dyn Backend>`).
  `PoimenBackend` (`poimen_backend.rs`) is its only implementation and the seam the tests use through `backend_fake.rs`.
  `agent_session.rs` holds the neutral agent types (`AgentSession`, `TranscriptAgent`, `session_of`, `PromptOutcome`).
  Start: `poimen_server.rs` (ping the socket, else start a detached `poimen-server` and wait), behind the `ensure_backend` command (always allowed).
  `gui_path.rs` is the login-shell `PATH` of a GUI app (used to find `gh`, `node` and the server).
  `poimen_server/systemd_scope.rs` starts it in a `systemd-run --user --scope` unit of its own on Linux with systemd (#1231, fallback: plain child; `launch` takes the starter as a closure for tests).
  Tests use a fake `Runner`; never start or stop a server in a test.
- Tauri commands (#1659): `src-tauri/src/lib.rs` keeps `run()` and the shared helpers (`Shared`, `SharedMachines`, `GithubClient`, `on_backend`, `on_routed`, `home_dir`) and defines no `#[tauri::command]`.
  A command lives in its area module under `src-tauri/src/commands/` (`agents`, `app`, `changes`, `github`, `machines`, `settings`, `spaces`, `tasks`, `terminals`, `transcripts`; the areas of `docs/agents/*.md`) or in the module of its feature (`quit`, `worktree_commands`, `files`, …), as a `pub(crate)` function.
  `commands/mod.rs` holds the one handler list (`commands!`, which gives `handler()` for `invoke_handler` in `run()` and the test list `GROUPS`): one command per line, grouped by area with a comment line per group, alphabetical by command name within a group, groups alphabetical.
  Adding a command: the function in its module plus one line at its alphabetical place in its group of `commands/mod.rs`.
  `commands/tests.rs` checks that every command registered before the move still is, that none is registered twice and the order; a command left out of the list otherwise fails only at run time.
- `src-tauri/crates/`: the Cargo workspace next to the app crate (`default-members` cover all, so plain `cargo test` in `src-tauri` runs everything).
  `poimen-protocol` (client-neutral wire types, socket path, parsing tests; the build-time channel `CHANNEL` (`POIMEN_CHANNEL`: `stable`, or `rc` for pre-release builds) names every path two installations could share (`Channel::named`: socket, `server.json`, `%LOCALAPPDATA%\poimen-server-rc`, `~/.config/poimen-rc`, server binary `poimen-server-rc`, hook marker and Copilot hook file), and `socket_path` ignores a `POIMEN_SOCKET` that is the other channel's default; the protocol and every request/event are documented in `docs/protocol.md`, version `PROTOCOL_VERSION`), `poimen-client` (blocking client: requests over short-lived connections, `subscribe` event stream, `ping_and_subscribe` on one connection, `pipe.rs`: `Connector`/`Pipe` for connections that are not the local socket, such as an ssh process; reused by the app, a later CLI and `poimen attach`; `transport.rs` is the local socket over `interprocess`: a Unix socket, on Windows a named pipe with a marker file and a DACL, no I/O timeouts or `shutdown` there) and `poimen-server` (daemon that runs every terminal in a `poimen-pty-host` of its own (ADR 0009, crate `poimen-pty-host`: owns PTY and child through `portable-pty`, ConPTY on Windows created in pass-through mode by the vendored copy `src-tauri/vendor/portable-pty`, see its `POIMEN.md`; host protocol in `docs/protocol.md`) and reads it as a client (`host.rs`, #603: `PtyHost` in `Config.pty_host`, the binary `poimen-pty-host[-rc]` next to the server through `PtyHost::beside_server`, a missing one is `spawn_failed` on `terminal.create`, never an in-process PTY; endpoint `hosts/<terminal id>` next to the socket; records strictly by `seq`, the last read kept per terminal with the endpoint, a dropped connection attached again after it; `exit` or a vanished host ends the terminal as an exit; input, resize, query answers and `kill` are host lines; tests use `PtyHost::launch(poimen_pty_host::spawn_in_thread)` (the real host in-process) and the scripted fake host of `tests/pty_host.rs`; `poimen-pty-host/tests/server.rs` runs the real binary; the sidecar build, `externalBin` and the per-version `stage` ship the host next to the server; adoption after a restart is #604), one per user on the socket under the runtime dir (Windows: `%LOCALAPPDATA%\poimen-server`, started from a per-version copy there; a Linux AppImage starts a per-version copy under `$XDG_DATA_HOME/poimen-server/bin` and its hooks call the stable link there, `poimen_server::stage_root`/`prepare`), spaces with terminals and per space tabs in order with a split tree each (`tabs.rs`: `Layout`, nodes addressed by a server-assigned `split_id`, `tab.*` requests, `tab.created`/`tab.changed`/`tab.closed`/`space.changed` events under the same lock as the terminal change; a closed or exited terminal leaves its tree, `terminal.create` gives a terminal a tab of its own), spaces, tabs, trees, the id counter and the running terminals persist in `server.json` (`store.rs`, `StoredTerminal`: host endpoint, last `seq`, size, agent status with its `seq`, tokens with TTL end; written on every change and before `server.shutdown` with `keep_terminals`); at start the server adopts the listed PTY hosts (#604, `lib.rs::adopt_terminals`, `host::reach`/`adopt`: ring replayed from `since` 0 as `Chunk::Replay`, whose queries are not answered again, a `gap` is one `gap_marker` line, a host that does not answer is dropped with a stderr line) and `Layout::reconcile` drops the leaves of the rest; never stopped by poimen, except a confirmed restart of an outdated server (`server.shutdown` with `keep_terminals`: list written, hosts and attachments released without events, `stopped` so it never writes again, lock released) and a confirmed "Quit poimen and stop server" (`server.shutdown` without, ends every terminal)).
  Per terminal it keeps an `alacritty_terminal` grid (`emulator.rs`, scrollback `POIMEN_SCROLLBACK`) fed from the host after a short coalescing (`pty.rs`: `coalesce`, default shell, terminal name, `PtyWriter`); `terminal.attach` (`stream.rs`, `Client::attach`) returns a snapshot (ANSI of screen, scrollback and modes) and then raw bytes with sequence numbers, under one lock per terminal so none is lost or repeated; a client has a bounded queue and is detached on overflow, never blocking the PTY; one controller (explicit take-over), many observers.
  Terminal queries (OSC 10/11/12/4, DSR, DA1/DA2) are answered from that grid by `TermStream::output` (`Emulator::take_replies`) only while no controller is attached (xterm.js answers otherwise); colors come from `server.set_colors`, sent by the app (`core/terminal-colors.ts`, command `set_terminal_colors`, `terminal_colors.rs` keeps the last scheme and pushes it after `ensure_backend`).
  `src-tauri/src/poimen_server.rs` starts it detached when absent (`ensure_running`, called by the backend through `ensure_backend`; fake `Runner` in tests).
  `ping` is classified against the bundled version: older server `Outdated`, other protocol `Incompatible` (reported as `outdated`/`incompatible` in `BackendStatus`, never a second server); `restart`/`stop` (commands `restart_server`, `quit_and_stop_server`) send `server.shutdown` (`restart` with `keep_terminals`) and are called only after the frontend confirmation (`core/server-restart.ts`: a restart names only the terminals without `survives_restart`, `kept` counts the others; `src/app/server-dialog/`); a stream whose server connection ended is `CloseCode::Lost` and `terminal-view` attaches again (`REATTACH_DELAYS_MS`, about 30 s); the `backend` setting and the `Backend` implementation are `poimen_backend.rs` below.
- `src-tauri/crates/poimen-core`: Tauri-free crate with the project-side logic, shared by the app and (later) the server and the console ([ADR 0006](../adr/0006-poimen-console-with-herdr-scope.md)).
  Holds `project.rs` (parsing, entries, teardown), `trust.rs`, `templates.rs`, `remote.rs`, the pure part of `layout.rs` (`Layout`, `PaneSpec`, `Split`, `SplitDirection`, `parse_layout*`, `resolve`, `resolve_origin`, `default_layout`), what these need (`tasks.rs`, `harness.rs`, `agent_actions.rs`, `gui_path.rs`) and `agent_events.rs` (the agent-events reducer, `LineTail`, `run_of`, fixtures `fixtures/agent-events/`), `settings.rs` (`parse_tasks`, `parse_space_templates`, `parse_trusted_projects`, `resolve_sidebar_rows`, `trust_project`/`revoke_project` and the comment-keeping config editor) and `schemes.rs` (user color schemes: `parse_scheme`, `load`; the app's `schemes.rs` keeps the watcher) and `snapshot.rs` (#586: the backend-neutral `Snapshot` of spaces, tabs and terminals every backend maps onto, the wire shape of the app's `snapshot` command; `AgentStatus` with `most_urgent`).
  The app crate keeps what needs a `Backend` in thin modules that re-export core (`pub use poimen_core::...`): `layout::apply`, `project::{start_setup, start_tab, run_entry}`; the other moved modules are used as `crate::trust`, `crate::templates` etc. through `use poimen_core::...` in `lib.rs`.
  Tauri commands stay in the app crate.
  CI `rust-server` and `windows` jobs list the crate.
  Also holds `git.rs`, `worktree.rs` (the #190 rules: base detection, branch template, collision rules; callable without Tauri or `Backend`; `cleanup` closes spaces through the `Spaces` trait, which the app implements over its `Backend` in `src/worktree.rs`), `github.rs` (`Client`, `Runner`, `open_issues`, `level_of`; the cache dir of `Client::rest` is a parameter, the app passes its app cache dir; fixture `crates/poimen-core/fixtures/github-open-issues.json`) and `task_start.rs` (`plan`, `space_label`; `start_tab` stays in the app's `src/task_start.rs`).
  The app crate re-exports them (`pub use poimen_core::...`) so its paths stay.
- `src-tauri/crates/poimen-pty-host/` (#602, ADR 0009): binary `poimen-pty-host`, one per terminal: creates the PTY (`portable-pty`, vendored ConPTY), spawns the child of a `poimen_protocol::host::SpawnSpec` (argv, cwd, env, size) and holds both until the child exits; never interprets output (no emulation, spaces, agent status or tokens).
  Started with one `HostStart` line on stdin (endpoint, spawn, `orphan_timeout_ms` default 24 h, `ring_bytes` default 1 MiB, `exit_linger_ms`), answers `hello` or `error` on stdout, then serves the host protocol (`docs/protocol.md`, "Host protocol", `host_version` 1, wire types in `poimen_protocol::host`) on its endpoint through `poimen_client::transport`: one client at a time (a new connection replaces the old with `replaced`), `attach {since}` replays the output ring (`ring.rs`, `gap` when it moved past), `input`/`resize`/`kill`, `exit {code}`; `seq` strictly increasing, never reset.
  Ends with its child, on `kill`, and after the orphan timeout without a client.
  `tree.rs` (#968) ends the whole tree on `kill`, the orphan timeout and the child's own exit: Unix every process of the child's session (SIGHUP, SIGKILL after `KILL_WAIT`; the only `unsafe` of the crate, `deny` otherwise), Windows a job object (kill on close); `exit` carries `tree` (`ended`/`unconfirmed`, optional), the server logs `unconfirmed`.
  Small on purpose (it is not updated with the server); not wired into `poimen-server` yet.
  Shipped as `externalBin` next to the server (`binaries/poimen-pty-host`, `-rc` on rc, built by `scripts/prepare-sidecar.sh`, also in the SSH server archive); `poimen_server::prepare` stages it from the server's directory into the same `<stage_root>/<version>/` (Windows, AppImage) and `prune` removes other versions only when no process runs from them (`/proc`, `ps`, on Windows a rename probe), so a host never loses its binary; macOS and the Linux packages run the installed file (#605).
  Tests in `tests/host.rs` start the binary with scripted children, among them the ConPTY check of ADR 0009 for the CI `windows` job.
- `src-tauri/src/poimen_backend.rs`: `PoimenBackend`, the one `Backend` (made at start in `lib.rs::make_backend`): server spaces, tabs and terminals become the backend-neutral snapshot (#586: `poimen_core::snapshot::Snapshot`, the wire shape of the `snapshot` and `machine_snapshot` commands: `spaces` with `cwd`, `tabs` with `root` and `active_terminal`, `terminals` with status, agent status and tokens, ids `space_id`/`tab_id`/`terminal_id`; spaces, rebuild and the worktree cleanup (`worktree::Spaces::view`) read it typed).
  `map_snapshot` over `space.list` and `terminal.list` (#513): tabs in the space's `tabs` order, numbered by it, with `root` (the split tree) and `active_terminal`; each terminal in its tab in leaf order; a terminal without a leaf (exited, or every terminal of a protocol 3 server) a tab of its own with its id, so none is lost; fixture `src/app/core/fixtures/poimen-snapshot-split-tab.json`, checked on both sides; the frontend reads it through `toSnapshot` in `core/snapshot.ts` (the neutral model `Snapshot` of `Space`s, `Tab`s with `Tab.root`/`TabTree` and `Terminal`s and its pure helpers; `core/backend.ts` holds the other backend-neutral wire types: `BackendEvent`, `StreamRecord`, `Mode`, `BackendInfo`, version labels, agent kinds); `tabPanes` orders the panes of a tab by its tree (`buildTree`), `tabTerminal` is the first leaf, `spaceRoot` the root terminal of a new space; until the split view the frontend shows each terminal as its own pane row and editor tab), a split is `tab.split`, `close_tab`/`rename_tab` are `tab.close`/`tab.rename`, renaming the only terminal of a tab renames the tab too, `tab.*` and `space.changed` events reach the frontend as backend events and invalidate the snapshot like every other event; `lib.rs::create_space_with` hands a new space to `space.create` with `layout` (`create_space_with_layout`: label, cwd, task `command`, the trust dialog's answer as `trust`) and maps `trust_required` onto the `trust` of `SpaceOutcome` for `src/app/trust-dialog/`, so the server gates the project file; `rebuild_space_with` and the preset path of `project::run_entry` send `space.apply_layout` (`Backend::apply_layout`: space, cwd, preset, trust answer; `LaidOut::Trust` goes to the same trust dialog, the server stores the trust) (#645; a backend that does not build layouts, only the test fake, is an error), streams are `terminal.attach` connections (`poimen_client::AttachmentWriter` sends input and resize on the attached connection).
  Records reach the webview through the `tauri::ipc::Channel` of `open_terminal` (`lib.rs::channel_messages`: PTY bytes raw, the rest JSON); there is no global `terminal` event.
  Agent start, prompt and rename work (see `poimen-client/src/agent.rs`).
  Never started or stopped by poimen beyond `poimen_server::ensure_running` and the confirmed `restart`/`stop`.
- OSC 7501 child records (#684): `poimen-server/src/records.rs` (`Records`: reports with an `id`, bounded to 256 by least recent update, subtree clear, `app` inherited; lifetime applied from `TerminalEntry::apply_signal` and `terminal_exited`), `Terminal.records`, event `terminal.records_changed`, `StoredTerminal.records`; shown by the app (`sidebar/spaces.ts` `recordRows`, folded above `RECORDS_SHOWN`) and the TUI (`RowKind::Record`).
- `src-tauri/crates/poimen-server/src/report.rs`: the `poimen-server report tokens|clear|agent|limits` CLI (`plan` is pure: args plus `POIMEN_TERMINAL_ID` to a request or `Skip`; `run` never fails the caller, usage errors exit 2).
  The server keeps tokens per terminal (`terminal.report_tokens`, `terminal.clear_tokens`, the name and TTL rules, owner = last source, a sweeper thread in `serve` expires TTLs, `terminal.tokens_changed` event, `Terminal.tokens`); `poimen_backend.rs` puts them in the pane's `tokens`, which is where the herdr backend's `$<name>` row tokens read them.
  Tests: `crates/poimen-server/tests/tokens.rs`.
- Logs (#966): `poimen-server/src/log.rs` (`line(log, component, message)`, `append` with rotation at 256 KiB, files 0600; `hook.rs` uses it) writes `server.log` next to `server.json` and stderr; every runtime `eprintln!` of the server goes through it (`Shared::log`), the CLI usage errors stay on stderr.
  `host::start` opens `hosts/<id>.log` as the host's stderr (also for the in-process test hosts, as an empty file); the host binary writes a start and an end line (`Host::start_line`, `serve` returns the reason); `Reader::run` removes the host log on `exit`, keeps it when the host vanished; `Server::bind` removes host logs older than 7 days.
  The state-file path and log time stamps are `poimen_protocol::files` (shared with the app); app command `server_log_path` (`src-tauri/src/server_paths.rs`).

- `server.json` durability (#967): `store::save` syncs, keeps `server.json.bak` and syncs the directory; `store::load` falls back to the backup, sets an unreadable file aside as `.damaged-<secs>` (three kept) and refuses a newer `version` (`load_or_refuse`: exit 1, line in `server.log` that `server_paths::describe` shows in the app).
  Tests: `store_durability_tests.rs`.
- Keep awake (#987): `poimen-server/src/awake.rs` (`Shared::awake_sweep`, run by `serve` every 5 s; tests give the clock and `Server::set_awake_command`).
  The hold is a helper process on a stdin pipe, so a release or a dead server ends it; the setting is read from the config file each pass.
  Frontend: `SpacesStore.awake` from `server.awake_changed`, `awake` item of the status bar, switch on the Agents page.
  Windows uses `SetThreadExecutionState` through PowerShell, not `PowerCreateRequest` (no Windows API crate in the server).
- Memory per terminal (#971): `poimen-server/src/memory.rs` (one `ps` table cached 30 s in `Shared.processes`, the tree of the child pid the host's `hello` gives, `Handle::child_pid`); on Linux the sum of PSS from `/proc/<pid>/smaps_rollup` per process, cached with the table in `Cache::tree_memory`, RSS of a process whose file cannot be read (#1606); `terminal.list` fills `Terminal.memory_bytes` and `memory_kind` (`pss`/`rss`) on its copies, events and `server.json` never carry it.
  The app shows it as the row token `memory` (`sidebar/spaces.ts`: `memoryText`, `spaceMemory` sums a space, `memoryTip` says PSS or RSS; in the default workspace, agent and terminal rows).
  Tests: `tests/memory.rs`, `sidebar-memory.spec.ts`.
- CPU load per terminal (#1607): the `%cpu` column of the same `ps` table and cache (`memory::Proc`, `tree_cpu` sums the tree of `Cache::current`, rounded); `terminal.list` fills `Terminal.cpu_percent` beside `memory_bytes`, the app maps it to the snapshot pane and shows the row token `cpu` (`cpuText`, `spaceCpu`) after `memory`.
  procps' `%cpu` is a lifetime average, not a delta between two reads.
  Tests: `memory.rs` unit tests, `tests/memory.rs`, `lib_tests.rs`, `sidebar-memory.spec.ts`.
- Processes of a terminal (#1608): `terminal.processes {terminal_id}` in `poimen-server/src/processes.rs`: one fresh `ps -A -o pid=,ppid=,rss=,%cpu=,comm=` per request, read without the `inner` lock, the tree via `memory::tree`; PSS from `/proc/<pid>/smaps_rollup` on Linux, RSS otherwise (`memory_kind`).
  Not cached and not in `terminal.list`.
  Wire types in `poimen-protocol/src/terminal_processes.rs`, client `Client::terminal_processes` (`poimen-client/src/terminal_requests.rs`, beside `list_terminals`).
  Tests: `processes_tests.rs`, `tests/processes.rs`.
  The UI is a sibling PBI.
- Resource history of a terminal (#1609): `poimen-server/src/resources.rs`.
  `resources::Sampler` in `Shared.resources` holds per terminal a ring of `CAPACITY` (60) samples and the memory and CPU peaks with their three largest processes.
  One thread samples every `INTERVAL` (10 s) with `processes::read_rows` and `processes::list`, without the `inner` lock while `ps` runs.
  It runs only while a running terminal has a child (`resources::roots`): `spawn_terminal` calls `resources::start`, the hibernation sweep `resources::ensure` (adopted and revived terminals), and the thread ends itself when no root is left (`Sampler::keep_running`, checked under `inner` then `resources`, the lock order of `start`).
  Closed terminals' histories are dropped there; nothing is persisted.
  Read with `terminal.resources` (`poimen-protocol/src/terminal_resources.rs`, `Client::terminal_resources`).
  Tests: `resources_tests.rs` (fake table, explicit times), `tests/resources.rs`.
- Listening ports per terminal (#1375): `poimen-server/src/ports.rs` (its own 10 s cache in `Shared.ports`, one fresh `ps` table for the trees via `memory::tree`, sockets from `/proc` on Linux and `lsof` on macOS, none on Windows); `terminal.list` fills `Terminal.listening_ports` beside `memory_bytes` and publishes `terminal.ports_changed` when a running terminal's ports differ from the last list (`ports::Cache::changed`).
  The app maps it to `listening_ports` of the snapshot pane.
  Tests: `ports_tests.rs`, `tests/ports.rs` (the test binary itself is the child that listens, set by `POIMEN_TEST_LISTEN`).
- Interactive output and lagging observers (#976): `pty::coalesce` takes an `interactive` check (`Outbox::input_within(ECHO_WINDOW)`, `outbox.rs`): a live batch that starts with at most `ECHO_BYTES` within 150 ms of an input is passed on without the 4 ms wait.
  In `stream.rs` only the controller is detached on a full queue; an observer is marked `lagging` (`Link.lagging`), its records are dropped and its writer (`write_stream`, polling every 50 ms while lagging) calls `TermStream::resync`, which queues `terminal.resized` and one `terminal.output` with the snapshot.
  Tests: `stream_tests.rs`, `pty.rs`, `tests/attach.rs` (`an_observer_that_does_not_read_is_thinned_not_detached...`).
- Attach snapshot extras (#974): `Emulator` runs with `kitty_keyboard: true`, so the grid tracks the flags a program pushed and the snapshot ends with `CSI > flags u`; `emulator/snapshot_pen.rs` holds the pen, `kitty_flags` and `link_sequence`; `dump_screen` writes OSC 8 around linked cells (a linked blank cell is not trimmed).
  `hibernate.rs::nudge_repaint` (called by `Shared::controller_attached`) resizes the PTY (not the grid) one row off and back after a controller attach on the alternate screen.
  Tests: `emulator_tests.rs`, `tests/pty_host.rs` (`a_controller_attach_to_a_full_screen_program_nudges_it_to_repaint`).

- Terminal history log (#973, [ADR 0015](../adr/0015-terminal-history-log-on-disk.md)): `poimen-server/src/history.rs` (format, `History` writer with a worker thread and a bounded queue, `read`, caps; tests in `history_tests.rs` and `tests/history.rs`).
  `Config.history_dir` (default `history/` next to `server.json`; tests give a temp dir).
  `TermStream::output` and `resized` queue the records (live output only, the replay of an adopted host's ring is not logged); `new_stream` sets `Shared.history`.
  Files 0600, directory 0700 (Windows: `icacls` owner-only).
  The setting and the read-only view are #1196, #1195.
- History checkpoints and the rebuild (#1194): kind `3` is a checkpoint (`Emulator::snapshot` bytes, size, the host `seq` it covers), kind `4` the host `seq` after an output record (`History::output_at`; `host::follow` tells the stream how far a batch reaches through `on_output(bytes, live, seq)`).
  `TermStream` queues a checkpoint every `CHECKPOINT_INTERVAL` (1 MiB) of output and `server.shutdown` queues one per terminal before it flushes; `start_log` (new terminal, or an adoption without a usable log) removes the log and writes the empty grid as its first checkpoint.
  Eviction (`Worker::shrink`) cuts at a checkpoint, so a log always starts at one (it may stay above the cap when the only checkpoint is far back).
  `adopt/rebuild.rs` restores the newest checkpoint that is valid (size set, starts with the reset), replays the records after it and gives the `seq` it covers.
  `adopt.rs::rebuilt` uses it when the log covers records of this host (`0 < seq <= hello seq`): the stream gets the grid, `host::adopt(.., read_from)` counts those records as read, so a `gap` the ring reports for them leaves no marker and one for later records marks only those.
  A dropped record (full queue) leaves a `Hole` record (kind `6`); a hole after the chosen checkpoint, or output without its `seq` at the end, makes the rebuild skip those (hole: the log is not used).
  A checkpoint is not written while a batch is fed chunk by chunk.
  The ring's replay is logged (with its seq) when the log lacks it.
  Tests: `adopt/rebuild_tests.rs`, `history_tests.rs`, `stream_tests.rs`, `tests/adopt.rs` (`a_restart_whose_log_covers_the_history_leaves_no_gap_marker` and the ones after it).
- Ended terminal from the history (#1195): `adopt.rs::ended` — a host that does not answer, whose space exists and whose log `rebuild`s, becomes a `TerminalEntry` with status `exited`, `info.from_history`, no host and `ended_endpoint` (the old endpoint, so `stored()` lists it again and every restart finds the log).
  `TermStream::ended_from_history` sets the grid, `exited` and `read_only` without writing to the log; `attach` then answers `read_only` in `Observe` mode and never registers a controller; `terminal_input` says `has ended; its history is read-only` before the controller check.
  `Layout::reconcile` keeps its tab (it is in the `live` list), `terminal.close` removes it (its log stays until #1196).
  No log, no space: dropped.
  Clients: the app maps the closing record to "the terminal ended; this is its history, read-only" (`poimen_backend.rs`, from `AttachResult.read_only`; the terminal view shows it as for an exited process), `poimen ls` says `ended(history)`, the TUI status line `ended, history (read-only)`.
  Tests: `tests/adopt.rs` (`host_gone_after_a_shutdown`), the parsing test in `poimen-protocol/src/lib_tests.rs`.

- Resume of an ended terminal (#1232): `TerminalEntry.last_agent` (`store::LastAgent`, persisted as `last_agent`) holds the latest `agent` + `session_id` + terminal cwd of a report with both (`terminal_report_agent`), kept after `/clear` and `gone`.
  `adopt.rs::ended` sets `hibernated` from it (or from the stored agent) when the harness has `resumeArgs` (`resumable`).
  `revive.rs::revive_ended`, called by `attach` for a control attach before the stream is looked up, starts a host under the same id (`TermStream::revive`: not read-only, a checkpoint that covers host record 0 because the new host counts from 1, the log goes on) and `hibernate.rs::resume_hibernated` types the command.
  Failure to start publishes `terminal.resume_failed` and leaves the history.
  Clients: `ended(can resume)` in `poimen ls`, `ended, can resume` in the TUI status line, the sidebar and the app (`Terminal.ended` of the snapshot).
  Tests: `tests/resume_ended.rs`.
- Scheduler (#1000, ADR 0020, `docs/protocol.md` "Schedules"): `poimen_core::schedules` parses `schedules[]` and `triggers` of the user config (the mode from `tasks::user_modes` only; invalid or unschedulable entries warn) and holds `Timing` (croner matches local wall-clock times, `instant` maps them through jiff, so daylight saving is handled in one place; chrono is unmaintained, `cargo deny` refuses it); `poimen-server/src/scheduler.rs` sweeps every second with the clock of `Shared.clock` (tests: `Server::set_clock`, `Server::schedule_sweeper`, `tests/schedule.rs`).
  State is `Inner.schedules` (persisted by `persist`, which returns whether it wrote: no start without it), a run ends in `terminal_exited` (which then keeps its leaf, so the ended run's tab stays until closed; not across a restart, #1305) or, for a terminal that is gone, in the next sweep; `server.shutdown` halts the scheduler.
  A space created for a run uses `create::Wanted::User` (no project file). #1096/#1597 (agent script schedules) build on this scheduler; the limits inside a triggered run are the runner's (`--triggered`).
- Schedule alerts (#1308): every `StoredSchedule::record` of a failed or skipped outcome goes into `scheduler/alerts.rs::Alerts` (collapsed skips, cap 100, `server.json` key `schedule_alerts`); `schedule.alerts`/`schedule.ack_alerts`.
  App: `core/schedules.ts::readAlerts` (session start via `follow` and `SpacesStore.onSessionStart`, and every `refresh`) -> `NotificationCenter.recordSchedules` (merges skips of one schedule and reason also across acknowledgements) -> ack.
  Never a toast.
- Script schedules (#1096, protocol 14): `scheduler/scripts.rs` keeps `ScriptRegistration`s (root, path, hash, `handled_ms`) in `State.scripts`, persisted as `server.json` `script_schedules`; `schedule.register`/`schedule.unregister` change them and persist before they answer (a failed write undoes the change).
  `schedule.list` reads each script outside the lock with the `agent-scripts` library (a dependency of `poimen-server` too, same tag as the app, hence its `rust-version`) and lists one `ScheduleInfo` per trigger with `kind: script` and the reason it cannot run; the trust check compares the file with the registered hash and `trustedScripts` and needs the schedule consent there (`TrustedScript::schedule`, #1357); the harness check uses the runner's user config (`harness::find`).
  `triggers.disabledScripts` is `Schedules::disabled_scripts` of `poimen_core::schedules`.
  Tests: `tests/schedule/scripts.rs` (part of `tests/schedule.rs`).
- Firing script schedules (#1597): `scheduler/script_runs.rs`, called at the end of every `schedule_sweep`.
  Each registration's file is read outside the lock (`scripts::read`); a read that matches the registered hash and the consent stores its valid triggers in the registration (`triggers`), and the due times come from those stored triggers, so a gone (`the script was removed`), changed, untrusted or invalid file still gets its due time recorded as `skipped` with the reason.
  The rest mirrors the command schedules: `handled_ms` is persisted before the start, `off` follows `triggers.disabledScripts` (switched on: nothing caught up), overlap is a `Running` run or the key `script|<root>|<path>` in `State.starting`, `maxRunsPerDay` counts the registration's `runs`, the pause skips.
  The start is `agent-scripts run <root>/<path> --expect-sha256=<hash> --triggered --dir=<root>` as the process of a terminal named after the script (placement `panel`) in the root's space; without one `script_space` creates an empty space (no layout, no project file).
  The runner is `poimen_core::script_runner::locate` (beside the server, then `PATH`, the same lookup as the app's script panes; tests: `Server::set_script_runner`).
  `State::ended` maps the runner's exit code with `outcome_of` (0 ok; 3, 4, 5, 6, 130/143 and others `failed` with the reason); `last` and `runs` are listed on the script's entries (`runs` on its first entry only, so the Runs view shows each run once), failures and skips go to the alerts.
  Tests: `tests/schedule/script_runs.rs` with a fake runner and the fake clock.
- Remote script schedules (#1359, protocol 15): `scheduler/remote.rs`.
  A registration with `machine` lives in `State.remote` (key machine, root, path; persisted in `script_schedules` with the local ones, split by `machine` on load), holds the `triggers` the app sent and never reads a file; trust and `disabledScripts` use `machine_root` (`<machine>::<root>`).
  `sweep_remote` (after `sweep_scripts`) turns a due time into `pending_ms` instead of a start and sends `Event::ScheduleDue` to subscribers of kind `App` only (`publish_to_app_kind`), again to a newer app subscription and every minute (`Announced`).
  `schedule.claim` persists a `Claim` (a `secret_id`) before it answers; `schedule.started`/`schedule.ended` find the registration by claim id.
  Remote runs are not in `end_lost_runs` or `State::ended`: their terminals are on the machine.
  Tests: `tests/schedule/remote.rs` with fake app subscriptions.

- Prompt draft (#1163, [ADR 0014](../adr/0014-hibernate-idle-agents.md)): `terminal.set_draft` on the attached connection (`TermStream.drafts`, per client id, removed in `remove` on detach and disconnect); `hibernate_sweep` skips a terminal with one.
  App side: `PromptBar` -> `AgentPrompts.draft` -> command `terminal_draft` (`stream_commands.rs`) -> `Backend::terminal_draft`; `poimen_backend/streams.rs` remembers the terminals with a draft and tells every stream of it, also one opened later (reattach, mode change).
  Additive: no `PROTOCOL_VERSION` step, an older server answers `unknown_method` and the app ignores it.
  Tests: `tests/hibernate.rs`, `poimen_backend/tests/more.rs`, `prompt-bar.spec.ts`.
- Automatic restart of an outdated server (#1293, ADR 0009 amendment): `src-tauri/src/poimen_server/auto_restart.rs` (`auto_restart`: only on `Ping::Outdated`; reads the running server first through `Surveyor::survey`: `terminal.list`, `agent.grants` and the non-`app` kinds of `ping.clients`, which an MCP `wait_agent`/`wait_any`, a scripted run (`watch_agent` subscribes) and the TUI hold; `Survey::held_by` says why it is held: a terminal without `survives_restart`, a grant or such a client; else `restart`; tests with a fake runner in `auto_restart_tests.rs`).
  The command `auto_restart_server` (`server_auto_restart.rs`, `Backend::auto_restart_server`, `local_only`: never a machine) runs it at most once per app session (a held result is not an attempt) and answers `restarted`, `held` or `failed`.
  `src/app/core/server-restart.ts` asks it by itself once the local status is `outdated`, not while the app holds a prompt draft (`AgentPrompts.drafts`) or a pending grant request or confirmation; `restarted` gives a toast (`SpaceActions.notify`), `failed` the notice with the error; `incompatible` and a newer server are never restarted.
  Reconnects: the app reattaches its terminals (about 30 s, mode kept); `poimen mcp` opens a connection per call, so only an in-flight wait is lost; the TUI and `poimen attach` end with their connection and are started again by hand (`poimen attach` holds no subscription, so the survey cannot see it).

## Compatibility with the last release (#969)

ADR 0009 promises that a server update keeps the terminals, and the app talks to a server that may be one release behind.
CI job `previous-release` (runs when `poimen-protocol`, `poimen-pty-host`, `poimen-server`, `poimen-client` or the workspace manifests change; needed by `ci`) builds `poimen-server` and `poimen-pty-host` from the latest stable tag in a second checkout and runs `crates/poimen-server/tests/previous_release.rs` (Unix) with `POIMEN_PREVIOUS_TAG`, `POIMEN_PREVIOUS_RELEASE_DIR` and `POIMEN_REQUIRE_PREVIOUS=1` (without them a local `cargo test` skips the two tests; run them by hand with a worktree of the tag built with `cargo build -p poimen-server -p poimen-pty-host`):

- the server of this tree adopts a host of the last release (`server.shutdown` with `keep_terminals`, a second server on the same state file, output, attach and input through the old host);
- the client of this tree pings the last release's server (`protocol` must equal `PROTOCOL_VERSION`, the condition under which the app's `classify` gives `Answers` or `Outdated`, never `Incompatible`) and attaches to a terminal on it.

A failure names both versions.
**When a break is allowed:** only as a protocol version step (`PROTOCOL_VERSION` up) that the app handles through the `Incompatible` path (`poimen_server::classify`: reported as `incompatible`, no second server, the user restarts the server after the confirmation).
Then the second test fails on purpose in the same change: adapt its expectation (the `ping` assertion) in that pull request and say so in the PR.
Changes to the host protocol (`host_version`) must keep the new server able to adopt the old host; a host protocol break needs a `host_version` step and the server must refuse (not adopt) an older host, with the terminal listed as not surviving (`survives_restart`).
The compatibility is not covered for a release more than one behind.
- Scoped write grant (#1211, [ADR 0018](../adr/0018-scoped-write-grant-and-lead-runs-for-orchestration.md), protocol 8): `poimen-server/src/confirm/grants.rs`, one grant per lead terminal.
  Persisted (#1453): `store::StoredGrant` in `server.json` `grants` (`deny_unknown_fields`; one grant that does not parse drops all of them, the spaces stay; a backup's grants are never loaded), written by `persist` after every change of `Grants.active` (request confirmed, revoke, prune) before the request answers; `Shared::restore_grants` in `bind` after the adoption keeps a grant only with its lead adopted and not exited, `expires_at` ahead by the wall clock and in the bounds of a request (at most `GRANT_MAX_SECS` ahead, no `write_terminal`, one per lead), drops missing spaces and a grant left with none.
  Pending asks are never written.
  Ended grants (#1454): `Grants.ended` keeps a grant removed by a revoke, a replacing request (`revoked`), the sweeper (`expired`, `lead_gone`) or a restore that dropped it for its lead or its end, as a `StoredGrant` with `ended` in the same `grants` key, until a day after its `expires_at`, at most 64; `agent.grant_check` with the `grant` the lead's run records (protocol 11) answers `ended {grant, reason}` for those and `lost {grant}` for an id neither active nor ended (no file, a damaged or newer file, a grant the restore rejected), only when no live grant covers the write; the id only ever turns a question into a refusal.
  A downgrade to a server without ended grants (#1453) reads the `ended` field as unknown and drops all grants of the file (fail-safe: its leads ask per call).
  A confirmed request and a revoke change and write the grants under the state lock (`change_grants`); after `server.shutdown` with `keep_terminals` wrote the file (`stopped`) they fail with `internal` and change nothing, so the next server never undoes an answered revoke.
  Tests: `tests/grants_restart.rs`, `store_durability_tests.rs`.
  `agent.grant_request` blocks like `agent.confirm`; the app answers with `agent.grant_answer` (deny, or narrow: fewer spaces, a lower limit, `worktrees: false`; wider is refused, also `worktrees: true` when not asked).
  Questions of MCP tasks (#1601): `confirm/questions.rs` keeps the questions of `agent.confirm` and `agent.grant_request` (a held call waits on a channel), and of `agent.confirm_open`/`agent.grant_open` (`confirm/open.rs`) with the answer, the asker and a used mark: `*_take` hands the answer out once (a grant is made then), `*_withdraw` takes it back; the reports sweeper times them out (`sweep_questions`), settled ones go after 10 minutes, a restart forgets them.
  `worktrees` (#1451, protocol 9) is stored on the grant and shown in the dialog and the overview. #1452 (protocol 10): `agent.grant_check` with `worktree: true` is covered only by a grant with `worktrees` and `start_agent` holding the source space; `agent.grant_add_worktree_space` adds the new worktree space by id (checks: `poimen_core::git::is_linked_worktree_of`, run before the grants lock; the grant checks, the push, the persist and `agent.grants_changed` in one `change_grants`).
  `agent.grant_check` answers `covered`, `needs_confirmation` or `refused` (over `max_agents`); the 1 s sweeper of `reports.rs` drops expired grants and those whose lead terminal is gone (`agent.grants_changed`).
  The running count reads `started_by` and the reported agent status, so a burst of starts before the first hook report can exceed the limit by the starts in flight.
  Revoking ends no terminal.
  App side: `core/agent-grants.ts`, `agent-grant-dialog/` (inside `AgentConfirmDialog`), the list with Revoke in the notifications view; Tauri commands in `src-tauri/src/agent_grants.rs`.
- Limit readings (ADR 0033, #1509): `poimen-server/src/limits.rs` asks the usage endpoint of `poimen-core/src/usage.rs` per Claude account, and the quota of the default Copilot login (`agents-and-hooks.md`), and keeps the newest reading in memory (nothing in `server.json`).
  The accounts are the `claude` entries of the user settings plus `default` (`~/.claude`, whatever `CLAUDE_CONFIG_DIR` says); a terminal without an account is `default`.
  An account is asked every 5 minutes while a terminal runs a Claude agent of it, or while any client is subscribed (then all of them); a 429 or a network error doubles the wait up to 30 minutes, a success resets it, a failure keeps the last reading and records the error text without the token.
  `limits.get` answers `LimitsSnapshot` (`poimen-protocol/src/limits.rs`); `limits.changed` goes to declared subscribers when a reading or an error changes, an older server answers `unknown_method`.
  A remote machine's server polls its own accounts, the local one forwards nothing.
  The Keychain item of a named directory is `Claude Code-credentials-<first 8 hex of sha256(dir)>` (to confirm on a Mac).
  Tests: `limits.rs` (backoff, change detection), `tests/limits.rs` (stubbed `LimitSource`, `Server::limits_sweeper`).
- Start gate (ADR 0033, #1510): `poimen-core/src/limit_gate.rs` (`start_gate`, pure) refuses a start at the threshold of a window of the account, with the window, use and reset time; no reading, one with an error or one older than 30 minutes allows it and the caller logs it.
  Callers: MCP `start_agent` (`poimen-console/src/mcp/limit_gate.rs`, over `limits.get`, before anything is asked or created; an older server has no gate; logs to stderr) and the scheduler (`Shared::start_gate`: a script of harness `claude` or `copilot`, a command whose program is one of them; the due time is skipped with the reason, logs to `server.log`).
  Both start on the `default` account; a program other than `claude` is never gated.
  App starts and `prompt_agent` use the same gate (#1804; `settings.md`, `console.md`), also for named accounts.
  Not gated: the scripts of remote machines, which an app starts.

## PTY byte path: measurement (#1615)

Output and input travel as base64 inside JSON lines on both hops (`encode_bytes`/`decode_bytes` in `poimen-protocol`), and this section records what that costs under a flood.
The measurement is local only, on one Linux machine with 16 CPUs; ssh and other machines are not measured.
Repeat it with `scripts/pty-flood-bench.sh [server-binary]`, which starts a separate `poimen-server` on its own socket, state and home directories and never touches the installed server.
Its client is `scripts/pty-flood-bench.mjs`, a Node stand-in for the app: it buffers the raw records in the timed window and decodes them after it, so its CPU is the receive cost only, and the Rust client and the app's Tauri Channel are not measured by it.
Settings: `SIZE_MIB` (default 100), `RUNS` (default 3), `PROFILE_BIN` (an unstripped build, for `perf`).
The share of the codec in the CPU is timed by `cargo run --release --manifest-path scripts/codec-share/Cargo.toml` (see below), since `perf` is not available here.
Throughput is the bytes received over the window, not the file size: a run that loses output shows the lower figure.
The flood is `cat` of a text file in one terminal; the client attaches in control mode and the timed window runs from the input that starts `cat` to `terminal.exited`.
Each CPU figure is the process's CPU time over the window, sampled every 20 ms.

Results of the release build of 0.55.0 (protocol 16), 100 MiB file, load average 5.9 to 6.5 at the start of the runs (re-run after the throughput fix; the first table is not kept):

| path | MiB/s | server CPU s | host CPU s | bridge CPU s | client CPU s | bytes received of 104 857 600 |
| --- | --- | --- | --- | --- | --- | --- |
| Unix socket, run 1 | 19.5 | 8.17 | 0.65 | - | 0.43 | 82.8 MB, 3 gap markers |
| Unix socket, run 2 | 19.7 | 7.79 | 0.69 | - | 0.43 | 76.7 MB, 3 gap markers |
| Unix socket, run 3 | 20.5 | 7.88 | 0.64 | - | 0.42 | 80.9 MB, 2 gap markers |
| `poimen-server stdio` | 20.2 | 7.67 | 0.61 | 0.13 | 0.42 | 77.7 MB, 3 gap markers |
| Unix socket, one run at load 9 (earlier run, not repeated) | 14.2 | 12.0 | 1.1 | - | 0.72 | 93.3 MB, 2 gap markers |

The Node client's decode after each run takes 0.11 to 0.13 s; it is not in the client column.

Lossless (the bytes equal the file) at smaller sizes over the Unix socket: 8 MiB at 17.7 MiB/s (server 0.7 s CPU), 30 MiB at 19.2 MiB/s (3.0 s), 50 MiB at 19.6 MiB/s (5.1 s), 64 MiB at 19.9 MiB/s (6.4 s); the stdio bridge is lossless at 30 MiB too (19.8 MiB/s).
The stdio bridge copies bytes unchanged (`docs/protocol.md`, "Remote hosts: `poimen-server stdio`"), and the app's Tauri Channel sends PTY output as raw bytes (`commands/terminals.rs::channel_messages`, test `emulated_output_goes_over_the_channel_as_raw_bytes`, not run in this measurement).

Finding: a flood above 64 MiB in one terminal loses output in the stream, with the four runs of 100 MiB losing 22 to 28 MB and the run at load 9 about 12 MB.
The records keep a contiguous `seq`, nothing detaches, and the stream announces the loss with `[poimen: earlier output lost, ...]` lines (2 to 3 in the runs that counted them); the server's log shows no entry.
The likely path is `host.rs` `QUEUE_BYTES` (64 MiB): past it the reader waits, the host drops the connection, and the reattach replays only the host's 1 MiB ring, so the rest is reported as a gap; the trigger (the reader getting more than 64 MiB ahead of the grid) is inferred from the size threshold and not traced.
A separate bug report is needed; this section does not fix it.

Share of base64 and JSON in the CPU: estimated, not profiled.
`perf` cannot sample on this machine (`/proc/sys/kernel/perf_event_paranoid` is 4 and the user has no `CAP_PERFMON`), so the share comes from timing the codec alone with the repository's own functions: `encode_bytes`, `decode_bytes`, `parse_host_line` and the `Event` serde, on 100 MiB in 16 KiB records (the host's read size), four runs.
Per 100 MiB: the host's base64 encode and line serialization take 0.18 s, the server's parse and decode of the host hop 0.08 s, and the server's base64 encode and serialization of the client hop 0.18 s.
Against the measured CPU of the four runs, that is about 3 percent of the server's CPU (7.7 to 8.2 s), 26 to 30 percent of the host's (0.6 to 0.7 s), and about 5 percent of the server and host together.
The base64 and the JSON are timed together, so their split is not stated; the rest of the server's CPU is not broken down.
The timing loop runs warm without the socket, the scheduler or the ring, so the live stream may spend more on cache and allocation; the figure is an estimate, not a bound.

Go/no-go for #975 (binary frames): no-go on this result.
Binary frames would remove at most the base64 and JSON work of both hops, about 5 percent of the server and host CPU of a flood on this machine.
Throughput is not the limit: 19.5 to 20.5 MiB/s over the socket is far above the output of an agent session.
Reopen #975 when a profile with symbols (on a machine that allows `perf`) shows the base64 and JSON share of the server above what the owner accepts.
