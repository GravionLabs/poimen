# Agents, hooks and harnesses

Agent status hooks, integrations, harnesses and agent actions.
Read before you touch these areas.
Notes on a change go here, not in `AGENTS.md`.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0005](../adr/0005-github-views-and-agent-harnesses.md): GitHub views and agent harnesses native in poimen, no herdr plugins.
- [ADR 0014](../adr/0014-hibernate-idle-agents.md): hibernate idle agents, off by default.
- [ADR 0022](../adr/0022-first-run-setup-without-network-calls.md): first-run setup: skippable local steps, no network call of its own.
- [ADR 0026](../adr/0026-worktree-starts-need-no-confirmation.md): a worktree start needs no confirmation once allowed.
- [ADR 0027](../adr/0027-remove-the-worktrees-of-finished-workers.md): remove the worktrees of finished workers, only those `start_agent` created, never forced.
- [ADR 0029](../adr/0029-multi-repo-task-spaces-and-repository-groups.md): multi-repo task spaces and repository groups.
- [ADR 0031](../adr/0031-accounts-per-agent-provider.md): accounts per agent provider: a config directory per account, no token.
- [ADR 0033](../adr/0033-limit-aware-pause-per-harness-account.md): limit-aware pause of agents per harness account.
- [ADR 0034](../adr/0034-starts-in-another-space-without-asking-behind-a-setting.md): starts in another space without asking, behind a setting.

## Notes

- Settings › Backend › Server (#845): a table Agent / CLI / Hooks / MCP / Action (`settings-view/backend-settings.html`, template `hookTable`); states are `hx-tag`s with tone and a glyph (`stateTag`), the action is named by `installAction` (Repair, Install hooks, Add MCP server, Install hooks and MCP; none for `unknown` or an agent whose CLI `get_harnesses` does not report), progress and errors per agent in `HooksOffer.installing`/`errors`; above it the server version, state, socket (`server_socket_path`) and "Restart server…" (`ServerRestart.askRestart`).
- `src-tauri/src/hooks.rs`: agent hooks of the poimen backend: `hooks_status` / `hooks_install` run the bundled `poimen-server integration status|install claude|copilot` through an `Exec` trait (faked in tests; tests never run the binary or touch real settings).
  Frontend `core/hooks-offer.ts` (offer once the backend runs, "Not now" in `core/ui-state.ts`) and `src/app/hooks-dialog/`.
  Accounts (#1602, ADR 0031): `hooks_status` adds one row per account of an agent whose hooks live in its directory (Claude Code: `<dir>/settings.json`, `hooks::account_settings`), with `account` set and `mcp` none; `hooks_install(agent, account)` installs into that file.
  `HooksOffer.statuses` keeps the default rows (the offer and the setup step read them), `HooksOffer.accounts` the account rows; `installing` and `errors` are keyed by `hookKey` (`agent` or `agent/account`).
  The Server table lists the account rows after the agents; the offer dialog lists the hook state of each account, and its Install also installs the accounts whose CLI was found and whose hooks are missing.
  Claude Code reads the hooks of `CLAUDE_CONFIG_DIR/settings.json`, so an agent started with an account reports working, blocked and done like one in `~/.claude`.
- `src-tauri/crates/poimen-server/src/claude.rs`: Claude Code integration of poimen-server: `map_hook` (hook payload to status; subagent events ignored), `run_hook` (`poimen-server hook claude`, run by `hook.rs`: silent outside a poimen terminal, first JSON value of stdin without waiting for EOF, 1.5 s cap, always exit 0; a report that does not get through is a line in `hooks.log` next to `server.json` and on stderr; tests in `tests/hooks.rs`) and `install`/`uninstall`/`status` of `~/.claude/settings.json` (path is a parameter; entries marked `# poimen-agent-hook`, `# poimen-rc-agent-hook` on rc, so both channels coexist and each manages only its own; the hook is silent in a terminal of the other channel (`HookEnv.foreign`); tests use temp dirs only, never the real home).
  `tests/hooks_windows.rs` of `poimen-server` runs the installed Claude Code and Copilot commands in PowerShell 5.1 and 7 on the Windows CI runner.
  The server stores hook-reported status per terminal (`terminal.report_agent`, stale `seq` dropped, `agent.status_changed`); `poimen_backend.rs` maps it onto `agent_status` of panes, tabs and workspaces and the backend-neutral `terminal.agent_status_changed` event (`backend::AGENT_STATUS_CHANGED`, data keyed by `terminal_id`).
  See `docs/protocol.md`.
- Permission requests and failed turns (#984): `claude::LATER_EVENTS` is the table of event and first CLI version (`events_for(cli)`, `parse_version`), the version comes from `claude --version` through the `CliVersion` trait (`SystemCli`; `check::Env::cli_version` for the machine check; tests fake it) and `Kind.cli`/`Kind::cli_version` pass it to `install`/`status` (`HookStatus {installed, missing}`).
  `error` is waiting everywhere through `needsAttention`/`Attention`/`tui/attention.rs` (already so for OSC 7501).
  `TerminalReportAgent.message_fallback` marks the tool text of a `PermissionRequest`, which `terminal_report_agent` does not let replace a notification text.
  The tests of `claude.rs` are in `claude_tests.rs` (line-count ratchet).
  Copilot has no version gate (unverified for older versions).
- Pause hook (#1511, ADR 0033): the one hook that holds its agent, `poimen-server hook claude-hold` (`claude_hold.rs`), an entry of its own on `PreToolUse` and `UserPromptSubmit` (`claude::HOLD_EVENTS`, marker `# poimen-hold-hook`, `# poimen-rc-hold-hook` on rc, timeout 24 h).
  `integration install claude` writes it when `limits.pause.enabled` is on and removes it when off (`claude::install_hold`; the status entries stay); `status` is `partially installed` while the entry does not fit the setting, so the app offers Repair after the setting changed.
  It asks `limits.hold` every 30 s and returns without output or decision once the server says `go`; no reading, no server or no answer in time returns at once with a line in `hooks.log`.
  The server (`Shared::limits_hold`, `limits.rs`) reads the settings at each poll and compares the agent's `CLAUDE_CONFIG_DIR` with the directory of the terminal's account: another login is never held.
  `Terminal.paused` (window, reset time) is in memory; `limits.changed` announces it, and it goes after 100 s without a poll (a killed hook).
  `limits.release` (#1512, `Shared::limits_release`) ends a pause early: the terminal gets `go` until the held window resets (`limit_gate::release_lasts`), whatever other window is at its threshold meanwhile; in memory, so a server restart holds again.
  Tests: `claude_hold_tests.rs` (the entry), `tests/hooks/hold.rs` (the hook), `limit_gate.rs` in `poimen-core` (thresholds).
- Signal (#1628, ADR 0033): the last stage, off by default; `Shared::signal_sweep` (`poimen-server/src/limits/signal.rs`) runs at the end of each limit sweep.
  A `working` agent whose account is at a hard threshold (`limits.signal`) gets the harness's `interruptInput` typed as it is, without Enter; no process signal, and the server log names the window and the reset.
  Once per terminal and window until that window resets (`Limits::interrupted`, in memory); an agent the user released with `limits.release` is interrupted too.
  Not touched: a `paused` terminal, a status of OSC 7501, and a Claude session whose transcript is not in the `projects` folder of the account's directory (an agent started by hand on another login).
  With `limits.pause` on, a new server interrupts no Claude agent for 45 s, until the hooks that hold have asked again.
  `interruptInput` is Esc for `claude` and `codex` (Codex has no account with readings yet); `copilot` and `opencode` want two presses and `gemini` is not verified, so they have none.
  Tests: `tests/limits/signal.rs`.
- Model of the agent (#1396): `AgentInfo.model` comes from `SessionStart.model` and `PostModelSwitch.to_model` (`claude::Report.model`; a switch is sent as `terminal.report_model` (`HookRequest::Model`), applied by `Shared::terminal_report_model` to the known agent without touching status, text or session; an older server answers `unknown_method` and the hook ignores it, never a stand-in status).
  Keep/clear rule is in `agent_state::reported_model`: no model keeps the one of the same session, a new session id clears it.
  Copilot, Gemini and Codex report none.
  No UI yet.
- Failed turn reset (#1110): `agent_state::reset_error_on_input` (called by `terminal.input`) sets an `error` status to `idle` when the input holds Enter (a prompt, `clear`); the server owns it, clients show the snapshot.
  A program with its own OSC 7501 status is left alone; a new turn is reported `working` by the hooks anyway.
- `src-tauri/crates/poimen-server/src/integration.rs` (#731): `KINDS`, the one table of agent kinds with hooks (`hook <kind>` and `integration install|uninstall|status <kind>` dispatch through it); `opencode.rs` is the fifth kind (below); `gemini.rs` is the third kind (Gemini CLI, `~/.gemini/settings.json`, status only, no transcripts) and reuses `claude::install_events`/`status_events`.
  Frontend side: `HOOK_AGENTS` in `core/backend.ts` (kinds, names, transcripts; `agentName`, `hasTranscripts`, `agentSupport`, `supportsFlow` derive from it); `hooks.rs::AGENTS` lists the kinds for the app.
- Codex CLI (#1380, `codex.rs`, fourth kind): Codex has no OSC 7501 report (poimen's own sequence; nothing in Codex emits it), so it reports through `notify` and its hooks.
  Version checked: Codex CLI 0.174.0, against its source at tag `rust-v0.174.0` (`codex-rs/hooks`, the generated input schemas in `codex-rs/hooks/schema/generated`, `codex-rs/config/src/hook_config.rs`, `codex-rs/features/src/lib.rs`); no `codex` binary was run.
  `notify`: one program in `~/.codex/config.toml`, run after a turn with the JSON event `agent-turn-complete` as its last argument (not on stdin); `poimen-server hook codex <marker> <json>` maps it to `done` with `thread-id` as the session id.
  Hooks: feature `hooks` (stable, on by default in 0.174.0), written as `[[hooks.<Event>]]` matcher groups with `[[hooks.<Event>.hooks]]` handlers (`type = "command"`, `command`, `commandWindows`, `timeout`), run by a shell with one JSON object on stdin (`hook_event_name`, `session_id`, `turn_id`, `tool_name`, `tool_input`).
  Our command is `'<exe>' hook codex <Event> # poimen-agent-hook`; `main.rs` hands the last argument to `run_hook`, an event of `codex::HOOK_EVENTS` reads the payload from stdin, anything else is a `notify` payload.
  Mapping: `SessionStart` and `Interrupt` idle, `UserPromptSubmit` and `PostToolUse` working, `PermissionRequest` blocked (tool text as message), `Stop` done, `SessionEnd` gone; a payload with `agent_id` (a subagent) is ignored.
  Codex runs a hook it did not ship only after the user trusted it in Codex (`hooks.state.<key>.trusted_hash`); poimen never writes that trust, so the hooks report once the user accepted them.
  The installer edits the file as text with `toml_edit` (other keys, hooks of the user and comments stay; our group is appended to an event, a group of ours at another binary is updated in place); `notify` holds one program, so a `notify` of the user (or of the other channel) is never replaced: install refuses, writes nothing and says why; `hooks` in another form (inline tables) is refused the same way; uninstall removes only ours (`[exe, "hook", "codex", "poimen-agent-hook"]`, `poimen-rc-agent-hook` on rc).
  Transcripts, tokens and the model of Codex are not read; no MCP entry.
  The harness default `codex` (`poimen-core/src/harness.rs`) has no resume.
- `src-tauri/crates/poimen-server/src/copilot.rs`: Copilot CLI integration, same pattern as `claude.rs`: `map_hook` accepts camelCase and PascalCase/snake_case payloads (event from the payload or the command line, `poimen-server hook copilot <event>`), the installer owns `~/.copilot/hooks/poimen-agent-state.json` (`poimen-rc-agent-state.json` on rc).
- Copilot quota (#1514, ADR 0033): `poimen-core/src/copilot_quota.rs` asks `https://api.github.com/copilot_internal/user` with the token of `gh auth token`, read at each poll and never stored; `premium_interactions` is the window `premium_monthly` of `copilot`/`default`.
  The endpoint is undocumented: an unexpected shape, a plan with `entitlement` 0, no `gh` or no login is an error and no window; `unlimited` is no window.
  The server asks only on a machine with `~/.copilot` or a running Copilot agent, so `gh` gives no token on a machine without Copilot.
  A Copilot terminal without an account is on `default`; named Copilot accounts stay unmapped.
  The monthly window uses the `sevenDay` thresholds; Copilot has the start gate, no pause (no blocking hook), and the signal only with an `interruptInput` of the user.
  Tests: `copilot_quota_tests.rs` with `fixtures/copilot-user.json`, `poimen-server/tests/limits.rs`.
- Reported limits (#1798, ADR 0033): a runner of `claude -p --output-format stream-json` pipes each `rate_limit_event` line to `poimen-server report limits [--terminal <id>] [--account <name>]` (`poimen-core/src/rate_limit_event.rs` parses it).
  The server (`poimen-server/src/limits/report.rs`, `limits.report`) puts the named windows over the readings of the account until the endpoint is read after them.
  The account is `--account`, else the terminal's, else `default`; the command does not look at `CLAUDE_CONFIG_DIR`, so a runner on another login passes `--account`.
- API-key budgets (#1809, ADR 0033): `limits.budgets` (`poimen-core/src/budgets.rs`) sets an amount per opencode provider and day or month of local time.
  The plugin reports the cost of each completed assistant message (`message.completed`), subagents included; only one it saw before it completed, because a fork copies completed messages with their cost under new ids.
  The hook sends `limits.spend`; `poimen-server/src/limits/spend.rs` adds it up and `limits.get` answers it as `budget_day` or `budget_month` of `opencode`/`<provider>`; the limit sweep announces the end of a period and a changed config.
  The sums are in `spend.json` beside `server.json`, with the message ids of the period (at most 2000, below that the completion time decides), so a message counts once.
  A config that does not parse keeps the last budgets and drops no sum; a removed budget drops its sum.
  Gates on it (#1847): `budget_day` and `budget_month` use the `sevenDay` thresholds of `limits.startGate` and `limits.signal`.
  A start is on the provider before `/` of its model (`limit_gate::start_account`; `--model` or `-m`, none: not gated), asked by the app, refused for MCP `start_agent` and scheduled commands; agent scripts and `prompt_agent` of a running opencode are not gated.
  A running opencode is on the provider of its last reported message (`terminal_id` of `limits.spend`, in memory; forgotten when opencode starts or exits in the terminal), unmapped before one.
  The signal types its `interruptInput`, which only the user's `harnesses` set; there is no pause for it (no blocking hook).
  Tests: `poimen-server/tests/limits/spend.rs`, `tests/hooks/spend.rs` (the plugin, needs `node`).
- `src-tauri/crates/poimen-server/src/opencode.rs` (#1382): opencode integration, checked with opencode 1.18.3.
  opencode does not report through OSC 7501 (no such sequence in its binary) and has no command hooks, so the installer writes a plugin of our own, `~/.config/opencode/plugins/poimen-agent-state.js` (`poimen-rc-agent-state.js` on rc; opencode reads `~/.config` on every platform), from the template `opencode_plugin.js` with the `poimen-server` path filled in.
  The file is found by its first line (`// poimen-agent-hook:`); a file of that name without it is refused, other plugins are never touched; `status` reports `plugin` only for the current text with an existing binary, so an older plugin shows as a repair.
  The plugin does nothing without `POIMEN_TERMINAL_ID` or in `serve`/`web`/`attach`; else it runs `poimen-server hook opencode` once per forwarded event, one at a time, with a flat payload (`event`, `session_id` of the root session, `child`, `status`, `permission`, `patterns`, `question`, `error`).
  `map_hook`: `poimen.start` (plugin loaded) idle, `chat.message`/busy `session.status`/`session.compacted`/a replied permission or question working, `permission.asked`/`question.asked` blocked, idle `session.status`/`session.idle` done, `session.error` error (not `MessageAbortedError`), `poimen.exit` (a `spawnSync` in `process.on("exit")`) gone; a subagent's session reports only its questions.
  A live `opencode run` (1.18.3) sent `poimen.start`, `chat.message`, `session.status` busy, idle, `poimen.exit`; `session.idle` did not come.
  No transcripts, tokens or model (out of scope of #1382).
  Since opencode reports, `never_reports` matches no built-in harness: `start_agent` waits for opencode and a grant counts it (ADR 0026 amended); the hookless path stays for the next built-in harness without hooks.
  Tests: `opencode_tests.rs`, `tests/hooks.rs`, `poimen-console/tests/mcp_grant.rs` and `mcp_write/opencode_start.rs` (the stand-in in `tests/support/opencode.rs` reports idle through OSC 7501).
- `src-tauri/crates/poimen-client/src/agent.rs`: `Client::start_agent` (types the quoted command line, resolves on the `SessionStart` report, 30 s) and `prompt_agent` (types text and Enter, refused while the agent is working or blocked); `PoimenBackend::agent_start`/`agent_prompt`/`agent_rename` use them (agent name = terminal name).
  Tested end to end with a fake agent script that reports through `poimen-server hook claude` (`crates/poimen-server/tests/agent.rs`).
- `src-tauri/src/harness.rs`: agent harness registry (`harnesses` in `config.json`, defaults `claude`, `copilot`, `opencode` and `gemini`): argv templates (`{model}`, `{prompt}`; `printArgs` for a headless one-shot call, default `-p {prompt}` for claude and copilot and `run -- {prompt}` for opencode, empty hides the commit message button of the Changes view) expand per element, never through a shell; `get_harnesses` adds availability (`resolve_program` on `child_path()`).
- Gemini CLI harness (#1381): `gemini` is a built-in default offered only when `resolve_program` finds it; it is not seeded (ADR 0022).
  Its argv is `--prompt-interactive {prompt}` to start and `--prompt {prompt}` headless, with no resume and no directory option.
  Written against Gemini CLI 0.72.0 (npm `@google/gemini-cli`, the latest release on 2026-12-06); not yet run against an installed `gemini`.
  `agent_start` takes `args: Vec<String>`.
  Frontend: the "Agents" section of `src/app/settings-view/`.
- Copilot CLI in an untrusted folder (#989, checked 2026-11-22 with Copilot CLI 1.0.114 under a pty in a folder missing from `trustedFolders`): `copilot -i <prompt>` shows "Confirm folder trust / Do you trust the files in this folder?" before the session exists; the prompt is not lost, Copilot keeps it as `initialPrompt` and submits it once the question is answered (the session's `events.jsonl` shows the `sessionStart` hook with the prompt, then the query).
  So the start sends nothing after the question and needs no wait; no code change.
  poimen never writes `~/.copilot/config.json` or marks folders trusted; the user answers the question in the terminal.
  Re-check when Copilot CLI changes its start.
  (`/tmp` folders showed no question.)
- `src-tauri/src/agent_actions.rs`: `github.agentActions[]` (ADR 0005): prompt templates per action (`id`, `label`, `on` issue/pr/milestone, `when`, `prompt`, `run`, `harness`, `model`, `batch`) so poimen starts agents without knowing a skill.
  Neutral defaults (Plan, Refine, Review, Fix checks, Resolve conflicts (#998: `when.conflicting`, `Pull.mergeable == CONFLICTING`; `run: worktree`, prompt merges `{base}`; off for a fork like Fix checks, `pushesToHead`), Address review comments), merged by `id` defaults, user (`Settings.agent_actions`, `settings::resolve_github`), project (`project.rs`, only when trusted, listed by `trust.rs`); `disabled: true` removes.
  Invalid entries warn and are skipped; `expand` fills `{nr}`, `{nrs}`, `{title}`, `{url}`, `{repo}`, `{branch}`, `{base}` in one pass into one argv element through `harness::build_argv`.
  `{log}` (#238, `on: "pr"` only; `Item.log`) is the file of the failed check logs: the default `fix-checks` is `run: worktree`, and after the PR worktree exists `AgentActions` calls `github_pr_ci_log` (`github::failed_logs`: failed runs of the head SHA, `gh run view <id> --log-failed`, last 200 KB per run; `changes::write_ci_log` writes `<worktree>/.agents/state/ci-failed-<nr>.log`, `.agents/state/` excluded once) and plans again with the path; a PR from a fork is offered disabled with the reason.
  Command `get_agent_actions(root)`; the Agents page of the settings lists them read-only with their source.
  Config file only.
  Running them (#346): command `agent_action_plan(root, id, repo, items, harness, model)` (`agent_actions::plan`: `expand` with the dialog's harness/model, split into `kind` and `args` for `agent_start`); frontend `github/agent-actions.ts` (`AgentActions`: pure `matches` of `when` against issue/PR rows, `offered`; `run: worktree` (#347) = `task_worktree`/`pr_worktree` per target, then `create_space` on it (label `#<nr> <title>` / `PR #<nr> <title>`, agent in the root pane, an existing space gets a new tab), errors name the step; `run: ask` always opens the dialog with a root/worktree choice, `run` = `create_space` on the root, then per launch in parallel `terminal_create` + `agent_start` named `<label> #<nr>`, summary notice of started and failed; `batch: once` is one agent), buttons in `issue-detail/` and `pull-detail/`, the `⋯`/context popup `agent-action-menu/`, the Shift+click dialog `agent-action-dialog/` (harnesses from `get_harnesses`) and palette entries "GitHub: <label> #<nr>" for the selection or open detail.
  Review (#237): the default `review` is `run: ask`; for it the dialog adds mode `worktree`/`diff only` (diff only = tab `review #<nr>` at the root) and "Post review on GitHub"; the fixed suffixes (`reviewSuffix`: `gh pr diff {nr}`, `gh pr review {nr} --comment`) go to `agent_action_plan` as `suffix` and are appended to the prompt by `agent_actions::plan`.
- Agent run badges (#348): `src/app/github/agent-runs.ts` (`AgentRuns`, root service, in memory): `AgentActions` records `paneId` to repo, numbers and action when an agent starts; `App` feeds it the pane statuses next to `Attention`; `working` shows `<label> running`, `blocked` `<label> waiting` (click focuses the pane) on list rows and detail panes; `done` or a closed pane removes the entry and reloads pulls and issues once (`advance` is the pure transition).
- Who started whom (#982): `start_agent` of `poimen mcp` sets `TerminalCreate.started_by` (the caller's `POIMEN_TERMINAL_ID`); `Terminal.started_by` is stored in `server.json` and goes into the snapshot (`started_by`).
  App sidebar: `nestTabs` (`sidebar/space-nodes.ts`) nests such a row below its starter's row in one space (not a start cycle, not a missing starter); a starter in another space is named by the row token `started_by` (`↳ name (space)`, `PaneRow.startedBy` from `starterOf` in `core/snapshot.ts`, in the default agent and terminal lines).
  Runs view: `Deliver.starterOf(card)` shows `started by …` for the terminal in `host["poimen.terminal"]`.
  TUI: the same token shows `↳ name` (rows are not nested there).
  Worker rows (#1575): a pane with `started_by` renders only the first line of its configured row (`renderRow`, name and state) and its `title` is `sidebar/worker-tip.ts` `workerTip` (harness and `--model`, branch, directory, `PaneRow.starter`, run, dispatch, report); `model`, `dispatch` and `report` come from `poimen_backend/worker.rs` into the snapshot terminal.

- Worktree start rule (#1554, ADR 0026): `start_agent` with `worktree` asks `agent.grant_check` first (a covered start follows the grant), then the rule (`poimen_client` `agent/worktree_rule.rs`, `Authorized::Rule`), else the per-call question.
  The server holds it (`poimen-server` `confirm/worktree_rule.rs`): setting `agents.worktreeStarts`/`worktreeStartLimit` (`poimen_core::worktree_rule`; no server home reads as `ask`, which is why tests without a home keep asking), the one-time question, and the workers in `worktree-workers.json` beside `server.json` (limit per first starter, ownership for `prompt_agent`/`stop_terminal`).
  Every `start_agent` and `run_session` registers its terminal (`agent.worktree_register`), so a worker's own starts count against the chain.
  The app: `core/worktree-rule.ts`, `worktree-rule-dialog/`, `core/worktree-rule-setting.ts` (Settings, Agents).
- Cross-space starts (#1791, ADR 0034): `agents.crossSpaceStarts` (`"allow"`; anything else, no home or an unreadable config asks) is read by the server at every start (`WorktreeRuleSetting.cross_space`, `agent.worktree_rule` `cross_space`).
  `authorize_write_with` (`poimen_client` `agent/session.rs`) returns `Authorized::CrossSpace` for `start_shell`, `start_agent` without `worktree` (both in another space) and `create_space` after a grant check and the worktree rule, before the per-call question; an agent start over the limit is refused with `worktree_limit_refusal`.
  `start_agent` and `start_shell` register the terminal with `cross_space` (`start_shell` also `uncounted`: owned for `prompt_agent`/`stop_terminal`, not counted), so the limit and the ownership are those of ADR 0026 under the server's lock; the notice (`agent.write_notice`) carries the command line and the prompt.
  Tests: `poimen-console/tests/mcp_cross_space.rs`.
- Done with a warning (#1152): OSC 7501 `tone=warning` with `state=done` (`emulator::Report.tone`, `protocol::TONES`; kept only for `done` in `lib.rs`/`records.rs`, so any later report without it clears it).
  `AgentInfo.tone` and `ChildRecord.tone` ride the snapshot, `agent.status_changed` and `server.json`.
  The app (`paneWarning`, `paneNeedsAttention`, `Attention.observe(…, warnings)`, `.status-done.warning` diamond, `done: warning`, tab tooltip `withWarning`) and the TUI (`Row.warning`, `Attention::observe_with_warnings`, icon `!`) count it like `blocked`/`error`; `poimen mcp` `list_terminals` returns `agent.tone`.
- Silent (#1119): the sweeper (`SharedState::mark_silent`) marks a `working` terminal silent when `reported_at` is older than `agents.silentAfter`.
  The only sign of life is a repeated OSC 7501 report (`output_signals` moves `reported_at` without an event) or a hook; terminal output does not count.
  A long-running program without a hook-capable agent (a loop waiting for CI) repeats its `working` report within `silentAfter`.
  Tests: `tests/agent_silent.rs`.

- Resume session (#986): "Resume session..." in the menu of a local space (new tab), of a shell pane (the pane at its prompt), the tab menu and the palette (`resumeSession`, the active pane).
  `poimen_core::agent_sessions::list(home, cwd, agents)` reads the earlier sessions of a directory: Claude Code from `~/.claude/projects/<dir name>/<session>.jsonl` (start from the first timestamp, last activity from the tail, first prompt = first typed user message or slash command; a file whose recorded `cwd` differs is skipped, directory names collide), Copilot CLI from `~/.copilot/session-state/<session>/` (`workspace.yaml` `cwd`, `created_at`, `updated_at`; a directory without `events.jsonl` is not listed).
  Command `list_agent_sessions(dir)` scans only harnesses with `resumeArgs`, newest 50.
  Frontend `core/session-resume.ts` (`SessionResume`, `resumeCommand` expands `{session}` per element, a hook kind runs under its id like the New pane dialog) and `resume-dialog/`; a harness without `resumeArgs` or not installed is not offered.
  Remote machines are not supported: the entry is disabled with `RESUME_REMOTE_REASON` (`resumeUnavailable`).
- Notify (#1017): `notify` in the user config, `{ blocked, done: { command (argv), url }, timeoutSeconds (default 10, 1 to 120) }`, parsed and run by `poimen_core::notify` (`resolve`, `from_root`, `expand`, `run`: a command through `gui_path::command`, a URL as a JSON POST through `curl`, each killed at the timeout).
  The server starts it from `Shared::publish` (`poimen-server/src/notify.rs`, `notify_event`): a status that differs from the last one seen for the terminal and is `blocked` or `done` runs the hook on a thread of its own, reading the config each time; a failure is a `server.log` line.
  The app's Settings > Backend > Notifications page (`settings-view/notifications-page`) shows the hooks and its Test button calls the command `notify_test` (`notify_settings.rs`, the same code, here in the app).
  Tests: `poimen-core` `notify` unit tests, `poimen-server/tests/notify.rs`, `notifications-page.spec.ts`.
  Examples for ntfy, Pushover and Telegram: `site/guide/installation.md`.
- Cleaning up after a worker (#1556, [ADR 0027](../adr/0027-remove-the-worktrees-of-finished-workers.md)): `poimen-server/src/finished_records.rs` keeps the records (`worker-worktrees.json`, lock order `inner` then `Finished.state`) and follows `agent.status_changed` in `publish` (so a `done` is seen even when the terminal closes at once); `finished.rs` sweeps every 5 s; the git checks are `poimen_core::finished_worktree` (every doubt is a reason to keep).
  `start_agent` sends `TerminalCreate.worker_worktree`.
  `last_typed_ms` ignores focus and mouse reports.
  Tests: `poimen-core/src/finished_worktree_tests.rs`, `poimen-console/tests/mcp_finished_worktree.rs` (sweeper with the test's clock, `Server::finished_sweeper`).
- Multi-repo task reach (#1438, ADR 0029): `Harness.add_dir_args` (`addDirArgs`, `{dir}`; `--add-dir={dir}` for claude and copilot: claude's `--add-dir` takes several values, the `=` form one, so the prompt after it stays the prompt; empty for opencode, which has no such option).
  `build_argv`/`build_resume_argv` take a `harness::Reach {cwd, worktrees}` and add the args for each worktree not under the cwd (`Reach::outside`, lexical); `Reach::default()` adds nothing.
  `poimen_core::task_reach`: `find_record(dir)` (the `.poimen-task.json` of `dir` or an ancestor whose `folder` is that directory), `reach_of(cwd)` (used by MCP `start_agent`, `agent/session.rs` and the hibernation resume, read before the server lock) and `repos_text(record)` (the `{repos}` value of `TaskVars`, a paragraph led by a blank line, empty outside a task; `DEFAULT_PROMPT` ends with `{repos}`, so a single-repository prompt is unchanged; `repos_of(dir)` fills it in `task_start::plan`, which takes the directory the task starts from: the app's `task_plan` and the TUI's `prepare_task`).
  A space in a task folder has `repos` (the record's list) in MCP `whoami` and `list_spaces`; any other space has no `repos` key.
  Templates, seeded layouts, agent actions and task modes start in the space's directory and pass `Reach::default()`.
  Tests: `harness.rs`, `task_reach.rs`, `task_start.rs`, `poimen-console/tests/mcp_task_repos.rs`.
