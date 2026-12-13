# Settings and schemes

User settings, import/export, color schemes and sounds.
Read before you touch these areas.
Notes on a change go here, not in `AGENTS.md`.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0002](../adr/0002-color-schemes.md): color schemes: bundled and imported, a derived chrome, the `colorSchema` setting.
- [ADR 0015](../adr/0015-terminal-history-log-on-disk.md): terminal history log on disk.
- [ADR 0021](../adr/0021-mcp-2026-07-28-and-its-extensions.md): MCP `2026-07-28`: tasks, events and skills, opt-in.
- [ADR 0028](../adr/0028-user-defined-status-of-a-space-and-a-space-board.md): user-defined status of a space and a board of lanes; no automatic GitHub moves.
- [ADR 0029](../adr/0029-multi-repo-task-spaces-and-repository-groups.md): multi-repo task spaces and repository groups.
- [ADR 0030](../adr/0030-azure-devops-access-and-source-roots.md): Azure DevOps through the `az` CLI and source roots.
- [ADR 0031](../adr/0031-accounts-per-agent-provider.md): accounts per agent provider: a config directory per account, no token.
- [ADR 0033](../adr/0033-limit-aware-pause-per-harness-account.md): limit-aware pause of agents per harness account.
- [ADR 0034](../adr/0034-starts-in-another-space-without-asking-behind-a-setting.md): starts in another space without asking, behind a setting.

## Notes

- Sounds (#724): `core/sounds.ts` (`Sounds`, the only file that touches `AudioContext`; tones generated with Web Audio) plays for the `Attention.observe` transitions that `app.ts` hands it (not for a machine that `Machines.blockedReason` blocks); silent for the first snapshot of a backend session (`SpacesStore.onSessionStart`), one sound per 2 s, blocked wins.
  `sounds` in the user config is parsed by `settings.rs` (`Sounds`, `SoundSetting`, warnings); the command `sound_file(kind)` (`settings::read_sound_file`) takes the path from the settings, never from the caller, and returns a regular file up to 1 MiB.
  UI: "Sounds" section of the Appearance page (`settings-view/appearance-settings`).
- `src-tauri/src/settings.rs`: user settings (`~/.config/poimen/config.json`, `poimen-rc` on rc through `config_dir`, optional Ghostty and Kitty configs; theme and `include` parsing in `terminal_import.rs`, files injected through `TerminalSources`); `get_settings` command plus a polling watcher emitting `settings`.
  Preferences only, never UI state; frontend side is `core/settings.ts`.
- `src-tauri/src/settings_transfer.rs` (#581): export and import of the user settings.
  Commands `settings_export(path, template?)` (`config.json` without `PER_MACHINE` = `trustedProjects` and `trustedScripts`, or one space template as `{"spaceTemplates": [..]}`; only a `.json` path), `settings_import_plan(path, mode, scope)` (writes nothing) and `settings_import_apply` (the plan made again inside `save_with` from the text read right before the write).
  The file (regular, up to 1 MiB, comments allowed) is validated entry by entry with `settings::resolve` (top-level keys, then their keys, arrays item by item; invalid entries listed, never written); `merge` deep-merges objects and `spaceTemplates` by name (a template that adds a loader warning, a second default, is invalid), `replace` drops keys the file lacks; the `PER_MACHINE` keys are skipped, kept and never written.
  The diff (dotted paths, `spaceTemplates[<name>]`) is written key by key through `set_path_text`/`remove_path_text`, falling back to the whole top-level key when the result would not parse as expected.
  Paths come from `tauri-plugin-dialog` (`TauriBridge.pickSaveFile`/`pickJsonFile`, capability `dialog:allow-save`).
  Frontend `core/settings-transfer.ts` (`SettingsTransfer`: pending plan, mode, apply), `settings-view/settings-import-panel` (the diff and Import/Cancel), page "Export & import" (group General) and Export/Import on the Spaces page.
- `src-tauri/src/schemes.rs`: user color schemes (WezTerm TOML in `~/.config/poimen/themes/`, parsed by `poimen_core::schemes`, which the TUI uses too); `get_color_schemes` command plus a polling watcher emitting `color-schemes`; frontend side is `core/user-schemes.ts`.
- Start gate (#1510, ADR 0033): `limits.startGate` `{ fiveHour, sevenDay }` (percent 1 to 100, defaults 80 and 85; an invalid field warns and keeps its default), parsed by `poimen_core::limit_gate::start_gate_thresholds`.
  `sevenDay` also gates the monthly premium requests of Copilot (#1514).
  The app's `settings.rs` only adds its warnings; the gate reads the file at each start (`thresholds_in`).
  How it works: "Start gate" in `backend-and-server.md`.
- Start gate of the app (#1804): `limits_start_gate(program, account?, machine?)` (`src-tauri/src/limits.rs`) answers the reason of `limit_gate::start_gate_now` or nothing, with the readings of the server the agent starts on and the thresholds of this computer.
  `src/app/core/start-gate.ts` (`StartGate.confirm`, one question per user action, a failing call is no reading) and `start-gate-dialog/`.
  Every start path the user asks for awaits it before it creates anything: `PaneActions.confirmNew`/`confirmStartAgent`, `AgentActions.run`, `TaskStarter.run`, `SessionResume.pick`, `changes/conflict-resolve.ts`; a new one has to as well.
  Templates, layouts, hibernation resume and `agent_prompt` are not gated.
- Pause (#1511, ADR 0033): `limits.pause` `{ enabled, fiveHour, sevenDay }` (defaults false, 90 and 95; an invalid field warns and keeps its default), parsed by `poimen_core::limit_gate::pause`.
  The server reads it at each poll of a pause hook; `enabled` also decides whether `integration install claude` writes that hook.
  How it works: "Pause hook" in `agents-and-hooks.md`.
- Signal (#1628, ADR 0033): `limits.signal` `{ enabled, fiveHour, sevenDay }` (defaults false, 98 and 99; an invalid field warns and keeps its default), parsed by `poimen_core::limit_gate::signal`.
  The server reads it at each limit sweep (5 s).
  How it works: "Signal" in `agents-and-hooks.md`.
- Open in editor (#1002): `src-tauri/src/editor.rs` (`open_in_editor(path, line?, column?)`).
  `editor` in `config.json` is a preset id (`vscode`, `cursor`, `zed`, `idea`, `webstorm`, `pycharm`, `goland`, `clion`, `rustrover`) or an argv array with `{path}`, `{line}`, `{column}` (a missing position is 1); without it the first preset found on the login-shell `PATH` (`gui_path::child_path`) is used.
  Run without a shell (each element is one argument), the launcher is reaped on a thread.
  An editor not found or an invalid `editor` is an error that names the setting; the frontend (`core/external-editor.ts`, `ExternalEditor`) shows it as a notice.
  Entries: sidebar space menu (`open-in-editor`, local spaces), explorer folder menu, file rows of the Changes view (the line is the last line number clicked in the diff, `DiffEditor.lastLine`) and the "Other findings" rows (finding file and line); palette command "Open in Editor" (directory of the active pane).
  A space of a machine (#1005, qualified id) opens over ssh: `open_in_editor` with `machine` (`editor::launch_remote`; the machine has to be connected, else its entry is disabled with the reason) runs `code --remote ssh-remote+<ssh> <path>` or `zed ssh://<ssh><path>` (path percent-encoded) with the `ssh` target of the machine; the `editor` setting has to be `vscode` or `zed` (an argv template or another preset is an error that says so), without it the first of the two on the `PATH`.
  The sidebar asks `open_in_editor` with `probe: true` (`ExternalEditor.refreshRemote`, on each space menu open) and disables the entry of a remote space with the error as the reason.
  The setting is read from the file at each call, not part of `get_settings`.
- Terminal history (#1196, ADR 0015): `terminalHistory` in the user config, `{ enabled, perTerminalMiB, totalMiB }` (defaults on, 8, 256; whole MiB from 1, an invalid field warns and keeps its default).
  Parsed by `poimen_core::terminal_history` (shared by the app's `settings::resolve`, which warns for import validation, and the server).
  The server rereads the file at most every 2 s (`Shared::refresh_history`) and applies it to the writer (`History::configure`) without a restart: off writes nothing (existing logs stay until their terminal closes; the log shows a `Hole` where output was skipped), the limits count from the next write.
  Closing a terminal (`close_entry`) removes its log; at start `history::sweep_orphans` removes logs whose terminal is not in `server.json`.
  The app writes it with `set_terminal_history` (`settings::save_terminal_history`, key by key); UI: Settings > Backend > Server, with the privacy note that terminal output is stored on disk.
  Export/import treat it like any key (`settings_transfer` test).
  It is a user setting only: there is no project-file key, so `docs/project-config.schema.json` does not list it.
- Snippets (#1007): `snippets[]` in the user config, `{ label, text, enter (default true), target ("terminal" default | "agent") }`.
  Parsed by `src-tauri/src/snippets.rs` (`parse`: an invalid or repeated-label entry is a warning and skipped; `set_text` rejects any warning), written key by key by `set_snippets` (the settings page "Snippets", `settings-view/snippets-editor`).
  Frontend model `core/snippets-model.ts` (`parseSnippets`, `offeredFor`: an `agent` snippet is offered for agent panes only), runner `core/snippets.ts` (`SnippetRunner`): `terminal` goes to `terminal_type` (`Backend::send_text`, or `send_input` with Enter; routed to a machine's backend, refused while it is offline), `agent` goes through `AgentPrompts.send` (`agent_prompt`, always submitted, so `enter` is ignored).
  Entries: palette "Snippet: <label>" (group Snippets, for the active pane; `CommandPalette.activePane`) and a "Snippets" group in the sidebar pane menu (`sidebar/snippet-menu.ts`); the tab-bar and split-leaf menus have none.
  The project file's `commands[]` are separate and unchanged.
  Export/import treat `snippets` like any key.
  Tauri commands that write one list key live in `settings_write.rs` (`set_layouts`, `set_space_templates`); the template save tests are in `settings_templates_tests.rs`, both moved out of `lib.rs`/`settings.rs` for the line ratchet.
- Keyboard page (#1009): `settings-view/shortcuts-editor` lists every action (groups of `SHORTCUT_GROUPS`) with its shortcut.
  Record installs a capture-phase `keydown` listener on `window` (so the app's own shortcuts do not fire), `core/shortcut-record.ts` (`recordAccelerator`) turns the event into an accelerator (primary modifier spelled `CmdOrCtrl`, letters and punctuation from `event.code`; Cmd, Ctrl or Alt or a function key is needed, as in the loader) and `shortcutConflict` names another action with the same accelerator before Save is enabled; Escape cancels.
  Writes go through `set_shortcut(action, accelerator)` (`settings_write.rs`, `settings_shortcuts::set_shortcut_text`): `null` removes `shortcuts.<action>` (Reset), `""` unbinds (Clear), other text is normalized and refused when invalid or used by another action; only that entry is written (`set_path_text`).
  `SettingsStore.write` is public for this editor.
- Settings frame (#1412, #1416): the settings tab (`SettingsView`, `settings-view/settings-view.ts`) only hosts `hx-settings-view` of helix-app (`provideHxSettings()` in `app.config.ts`): search, tree and breadcrumb are helix's, `page` and `collapsed` are bound to `UiState.settingsPage` and `UiState.settingsCollapsed` (`setSettingsCollapsed`).
  Pages live in `HxSettingsRegistry`; a stored or deep-linked id is looked up with its `resolve` (retired ids lead to their page, unknown ids to the first page).
  The view renders one component per group that registers its pages and holds the templates of their custom items: `AppearanceSettings`, `WorkspaceSettings`, `BackendSettings`, `GeneralSettings`.
  A static `@ViewChild` holds each template: helix reads it in the first change detection, before a signal query has a value.
- Adding a setting (#1416): register an item (`toggle`, `select`, `segmented`, `text`, `number`, `action`, `readonly`) in a section of the page, or for anything else a `custom` item with a template and `keywords` (the search reads labels, descriptions and keywords, not the template or a section description).
  A new page is an entry in the registration file of its group (`workspace-settings.ts`, `backend-settings.ts`, `general-settings.ts`); there is no category list, no `labels[]` and no `@case`.
  When a page id goes away, `registry.retire(old, new)` in the registration file of the page that took over.
- General pages (#1416, `settings-view/general-settings.ts`): `generalPages` adds "Export & import" to helix's General group (always last, order 1000): two `action` items and one `custom` item with the transfer's error, outcome and `SettingsImportPanel`.
  The Setup page has the section "Agent skills" (#1345): the action "Install skills" (disabled while busy or when nothing would be written) and a `custom` item (template `skillFiles`) listing per agent the files of `skill_stubs_plan` with their action (New, Update, Up to date, Kept with the reason); `core/skill-stubs.ts` (`SkillStubs`) calls `skill_stubs_plan` when the page registers and `skill_stubs_install` (`src-tauri/src/skill_stubs.rs`, agents whose config directory exists).
- Backend pages (#1415, `settings-view/backend-settings.ts`): `BackendSettings` (rendered by `SettingsView`, no own output; static `@ViewChild` templates) registers the group `backend` (order 200) with Server, Notifications, Machines and Agents from `backendPages`.
  Agents also holds the switch of ADR 0034 (#1791): `agents.crossSpaceStarts` (`"allow"` or `"ask"`, written by `set_worktree_rule` with `crossSpace`, read back as `cross_space` by `get_worktree_rule`, `core/worktree-rule-setting.ts`), and the limit `agents.worktreeStartLimit` labelled "agents started without asking".
  Server info is `readonly` items, "Restart server…" an `action`, the switches are `toggle` items (`description` = hint); hooks table, harnesses, models, agent actions, supported agents and the two child components are `custom` items whose `keywords` are the texts inside them.
  The two terminal history limits are `custom` items (the label is the first keyword) with a native number input that saves on `change`, not helix `number` items: `hx-input-number` saves on every key and clamps to `min`, so typing a new limit would make the server drop history down to the first digit.
  While a write error is set, every Backend page shows it in a first section (`write-error`).
- Workspace pages (#1414): `settings-view/workspace-settings.ts` (`WorkspaceSettings`, rendered by `SettingsView`, no own output, static `@ViewChild` templates) registers the group `workspace` (order 100) and its pages (`workspacePages`).
  Simple switches are helix `toggle` items that save on change (Explorer "Show hidden folders", the two Palette sources, "Pause all schedules"); a failed write puts the switch back (helix reads `get` again) and shows in the page (`writeError` on Explorer and Trusted projects, the editor's own message on Palette and Schedules).
  Lists and editors are `custom` items without a label whose `keywords` are texts of their template (the spec checks it); an editor keeps its own Save button.
  helix marks only labels on a search hit, so `styles.css` outlines `.hx-settings-hit .page-content`.
  The explorer root helpers (`moved`, `withRoot`) live there too.
- Appearance page (#1413): helix's page (`provideAppearanceSettings()` in `app.config.ts`, `settings-view/appearance-settings.ts`): Theme and Fonts are helix's sections; poimen adds Color scheme (`custom` item: mode, the dark and light listboxes, preview on focus/hover), Terminal font (`custom` row) and Sounds (`custom` item) as `appearance.extraSections`, registered by `AppearanceSettings` (rendered by `SettingsView`, no own output; static `@ViewChild` templates) through `AppearanceSections`; a write error shows as a section before them.
  `provideAppearanceSettings` registers helix's page again with each section passed through `AppearanceSections.adapt`: the theme item becomes a `custom` control without heading or label, and the UI font items one `custom` row (family and size side by side, datalists), as on the former page; helix's `hx-input-number` clamps and saves per key, so the size fields are plain number inputs that save on change, a size out of range shows the message and writes nothing, and an empty terminal size clears it (platform default).
  `appearance.store` is `appearanceStore`, backed by `SettingsStore` (`theme`, `uiFontFamily`, `uiFontSize`), so config.json stays the only place of these values (no `HxTheme` storage key) and export/import and the watcher keep working; `density: false`, because poimen sizes its controls in px and compact density only shrinks helix's rem-sized parts.
  helix sets the root font size (the rem base) from the store; poimen's UI font size is the body size (`--font-size-ui`, `applyUiFont`), so `styles.css` keeps the rem base at `initial`.
  Light/dark: `core/appearance-sync.ts` (`followAppearance`, the effect of `app.ts`): no own `prefers-color-scheme` watcher, `HxTheme.mode` is the stored `theme` (`system` follows the OS); a single scheme that fixes light or dark calls `HxTheme.setDark` (the stored theme stays) and wins, as the effect reads `HxTheme.dark()` and applies it again; a side of a pair (`sync(name, false)`) leaves light/dark to the theme.
  While `ColorSchemeService.previewing()` the effect applies nothing; `revert()` ends the preview (also when the page goes away).
- Settings page layout (2026-11-23): `settings-view.css` styles only the host of `SettingsView` (a flex shell with `overflow: hidden`), so no child component may use it (it clipped and squeezed their text).
  Custom pages share `editor-base.css` (hints, rows, fields; listed before the component's own file in `styleUrls`), the tab editor and the template form share `pane-grid.css`, and the rest is in the editor's own file.
  A spec that renders them sets `styleUrl` and `styleUrls` to `undefined` (`settings-editors.mock.ts`).
  The page width comes from helix's `.hx-settings-page` (800px, left-aligned); pages with tables or editors (`wide` in `workspace-settings.ts`: spaces, layouts, snippets, palette, schedules, keyboard; `backend-settings.ts`: machines) set `wide: true` (1200px); `settings-layout-css.spec.ts` checks both; text (`.hint`) caps at 80ch.
  `MachinesPage` has its own encapsulated styles (`.hint`, `.rows`, `.row-item`).
  Look at the pages without Tauri: `ng run poimen:serve:demo`, then `scripts/browser/playwright.mjs` (`withBrowser(TARGETS.demo, ...)`), open Settings and click the page names.
- Palette sources and hidden entries (#1218): `palette` in the user config, `{ sources: { scripts, skills } (default on), hidden: { "<repo root>": [{ source, name }] } }`, parsed by `settings_palette.rs` (`Palette`, an invalid field warns and keeps its default; `hidden.source` is the detected entry's own source, `npm` or `skills`), written whole by `set_palette` (`settings_write.rs`, `set_text` refuses any warning).
  Never in the repository.
  A skill follows `sources.skills`, every other detected entry `sources.scripts`.
  `CommandPalette.detectedItems` filters through `core/palette-settings.ts` (`sourceShown`, `isHidden`); the root is `ProjectEntries.root` (`repo_root` command, `git toplevel` of the space directory).
  Hide: the "Hide" button of a detected row or Shift+Delete (`CommandPalette.hideDetected`, `core/palette-visibility.ts`); show again: settings page "Palette" (`settings-view/palette-editor`); the source switches are toggle items of that page.
  Poimen commands and `commands[]` cannot be hidden.
  Export/import treat `palette` like any key.
  The sounds tests (`settings_sounds_tests.rs`) and `Watches` tests (`watches_tests.rs`) moved out of `settings.rs`/`lib.rs` for the line ratchet.
- Schedules (#1000): `schedules[]` and `triggers` are parsed by `poimen_core::schedules`; the app's `settings.rs` only adds its warnings (`src-tauri/src/schedules.rs`, which also holds `schedules_list` and the writes `set_schedule_enabled`, `set_schedules_paused`).
  Page "Schedules" (`settings-view/schedules-editor`) and the "Scheduled runs" of the Runs view (`deliver/schedule-runs`) read `core/schedules.ts`, which polls `schedule.list` of the local server while one of them is open.
  Machines have no schedules.
  The status bar hint and the sentence of the quit confirmation (#1309) read the same service: `Schedules.follow` polls for the life of the app, and `hint`/`active` are empty after a failed read (older or unreachable server).
- Pinned scripts (#1317): `pinnedScripts` in the user config, `{ "<repo root>": ["<script name>", …] }` in the pinned order, parsed by `settings_pinned_scripts.rs` (a list with a repeated name keeps it once; an entry that is not a list of non-empty names warns and is skipped, so the write of `set_text` refuses it), written whole by `set_pinned_scripts` (`settings_write.rs`) from `SettingsStore.setPinnedScripts`.
  Never in the repository.
  Export/import treat it like any key (roots are paths of this machine).
  Used by the toolbar and the Scripts tab, see `frontend.md`.
- `spaces.board.lanes[]` (#1603, ADR 0028): the lanes of the space board, `{id, name, color?, suggest?, start?}`; resolved by `src-tauri/src/settings_spaces.rs` (with `spaces.layout`), exposed as `boardLanes`.
  See "Space board" in `frontend.md`.
  Editor (#1604): page "Board lanes" (`settings-view/board-lanes-editor`, pure edits in `core/board-lanes-edit.ts`): rename, recolor, reorder, `start` and `suggest` write the whole list through `set_board_lanes` (`settings_write.rs`, `settings_spaces::set_lanes_text`, which refuses what the loader would warn about, an empty list included, and writes only `spaces.board.lanes`); add makes a slug id from the name, ids never change on rename.
  Remove opens `board-lane-remove-dialog` (an `app-dialog-shell`; target lane, the first other by default): `SpaceBoardMove.move` writes the target to each space of the lane whose machine is reachable, then the entry goes; a failed move keeps the entry, spaces on a machine that is blocked keep their id (the board shows them in the first lane).
  The last lane cannot be removed.
  Export/import treat `spaces` like any key.
- Repository groups (#1436, ADR 0029): `repoGroups[]` in the user config, `{ name, repos: ["owner/repo", …] }`, parsed by `src-tauri/src/repo_groups.rs` (`parse`; there is no user-config schema file, and the parser sits there like `snippets.rs`, not in `poimen-core`).
  A group never stores a path: an entry resolves to the clone under `reposDir` (`poimen_core::repos::locate`).
  An entry that is not `owner/repo` warns but stays in the group, and `set_text` accepts it, so a write of the whole list never drops an unknown or missing repository; a missing name, a repeated name or a non-string entry is a warning and skipped, and refuses a write.
  Written whole by `set_repo_groups` (`SettingsStore.setRepoGroups`).
  `repo_group_states(repos)` reads each entry (`cloned`, `not-cloned`, `invalid`, `occupied`) without cloning or fetching.
  UI: page "Repository groups" (`settings-view/repo-groups-editor`, list and edit form, entries shown as "not cloned" or "not owner/repo") and the Explorer folder menu entry "Create repository group…" (`explorer/repo-group-dialog`), offered on a folder that is not itself a repository and has git repositories one level below (`scan_repo_folder`: `.git` entry, `owner/repo` from `origin`; one without a GitHub origin is listed but not offered); they are preselected.
  Not done: grouping spaces in the sidebar, starting the multi-repo task (#1437).
  Export/import treat `repoGroups` like any key.
- Source roots (#1715, ADR 0030): `sourceRoots[]` in the user config, `{ path, provider: "github" | "azure-devops", url }`, parsed by `poimen-core/src/source_roots.rs` (`parse`, `set_text`, `root_of`, `user_roots`; the app's `source_roots.rs` re-exports it and holds the `set_source_roots` command; called from `resolve_with`).
  The parser rejects an unknown provider, a URL that does not fit its provider, a relative path and a repeated path; the legacy `<org>.visualstudio.com` and ssh forms of Azure DevOps are accepted and stored as `https://dev.azure.com/<org>/<project>` (project percent-encoded).
  `root_of(dir, roots)` is the longest match by path segments, with the case rules of the platform's file system.
  Written whole by `set_source_roots` (`SettingsStore.setSourceRoots`).
  Per machine: `sourceRoots` is in `PER_MACHINE` of `settings_transfer.rs`, so export leaves it out and import keeps the local list.
  UI: page "Source roots" (`settings-view/source-roots-editor`) and the Explorer folder menu entry "Define as source root" (`explorer/source-root-dialog`); a folder that is a root carries a "root" badge.
- Script schedules in the UI (#1358): the switch of one script schedule is `triggers.disabledScripts` (`poimen_core::schedules::set_script_enabled_text`, command `set_script_schedule_enabled(root, path, enabled)`; the script file is never touched, a root left without a path is removed).
  `core/schedules-model.ts::scriptScheduleStates` groups the `kind: script` entries of `schedule.list` by script (soonest next run, newest last result, first reason).
  The Scripts tab row (`ScriptsView.schedule`) shows next run, the last result as a tag (the reason as tooltip), the switch, why it is not scheduled (waiting for trust, needs consent, the server's reason, paused; a user script has none) and the tools a triggered run drops (`ScriptRow.droppedTools`, from the harness's `triggered` lists); the schedules page has its own group "Agent scripts".
  There is no schedule event: both views poll `schedule.list` through `Schedules.watch`.
  A remote space's scripts show no schedule row, only the hint of #1093.
- `mcp.skills` (#1303, ADR 0021): `true` makes `poimen mcp` serve the orchestration skill over the MCP Skills extension; absent, `false` and anything but a boolean are off.
  Only `poimen mcp` reads it (`mcp/skills.rs::enabled_in`, from the file on every request); the app has no switch yet, edit `config.json`.
- Accounts per agent (#1351, [ADR 0031](../adr/0031-accounts-per-agent-provider.md)): `accounts` in the user config, `{ "<harness id>": [{ name, dir }] }`, parsed by `poimen_core::accounts` (`resolve`: an entry with any other key, an empty or long name, a relative `dir` or a second name per agent warns and is skipped; shared by the app's `settings::resolve`, so an import never writes such an entry, and the server).
  The harness names its variable in `accountEnv` (`harness.rs`, `CLAUDE_CONFIG_DIR` for `claude`, none for the others); `accounts::env_for` resolves harness, account and `~` into the environment.
  Start: `agent_start` takes `account` (`backend::AccountChoice`), `poimen_backend/agent_start.rs` calls `terminal.set_account` (the server checks the account in its own settings, keeps the name on the terminal and answers the env) and types the line with `poimen_client::agent::command_line_with_env` (POSIX `NAME='dir' claude`, PowerShell `$env:` set before and removed after); without an account it clears the terminal's (an older server's `unknown_method` is ignored).
  Resume: `hibernate.rs` builds the resume line with the env of `Terminal.account` (persisted in `server.json`); an account removed from the settings fails the resume with the reason.
  The account lives as long as its agent: a `gone` report that is not the server's own exit for a hibernation clears it (`TerminalEntry::note_status_for_resume`), `terminal.set_account` is refused while the terminal has an agent, and the app clears it again when the start typed nothing (cmd.exe).
  UI: an Account select in the Start agent and New pane dialogs (`pane-dialog`, `core/accounts.ts`) for an agent with accounts; the tab tooltip (`tabMarks`, `withAccount`) names it.
  Page "Accounts" (#1602, Backend group, `settings-view/accounts-editor`, `core/account-setup.ts`): the accounts with the hook state of their directories (`HooksOffer.accounts`), "Add account" and "Remove".
  "Add account" (`app-dialog-shell`) asks for a name and a directory (default `~/.<agent>-<name slug>`, it follows the name until typed); only a harness with `accountEnv` is offered.
  `account_add` (`src-tauri/src/accounts.rs`) checks the entry (`accounts::check_new`: harness, name, dir, a free name), creates the directory, installs poimen's hooks into `<dir>/settings.json` (`hooks::install_account`, `poimen-server integration install claude --settings <file>`, no MCP entry) and only then writes the account (`accounts::add_text`, only `accounts.<agent>`); a failed step writes no account.
  Then `PaneActions.openTerminalIn(dir)` opens a terminal (a tab of the space containing the directory, else a new space for it) and `account_login` calls `terminal.set_account` and types the CLI with the account's environment (`start_unreported_in`), so the user logs in there; poimen reads no credential.
  A login that does not start leaves the account added and says why.
  "Remove" (a confirmation) runs `account_remove`: `poimen-server integration uninstall claude --settings <file>` when the directory exists, then `accounts::remove_text`; the directory and its login are never deleted, and a failed uninstall keeps the account.
