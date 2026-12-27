# Settings and schemes

User settings, import and export, color schemes, sounds and accounts.
Notes follow the rules in `docs/agents-md-refs/notes.md`.
Read the topic file before you touch its topic; the topic files name the ADRs of their topic.

A release whose `config.json` shape changed adds a full fixture, named by its version, in `src-tauri/tests/fixtures/settings/` (ADR 0039).
A failing fixture test means a migration is missing: never edit a fixture.

- `settings/user-config.md`: before you touch the loading or writing of `config.json`, or its export and import.
- `settings/settings-view.md`: before you touch the settings tab, add a setting or change a settings page.
- `settings/appearance.md`: before you touch the Appearance page, light and dark, the fonts, color schemes or sounds.
- `settings/commands.md`: before you touch shortcuts, snippets, the palette's sources and hidden entries or pinned scripts.
- `settings/editor-and-history.md`: before you touch "Open in Editor" or the `terminalHistory` setting.
- `settings/limits.md`: before you touch the `limits` settings or add a path that starts an agent.
- `settings/accounts.md`: before you touch `accounts`, the Accounts page or the account of a start or resume.
- `settings/schedules-and-skills.md`: before you touch the Schedules page, the schedule of a script or `mcp.skills`.
- `settings/repositories.md`: before you touch repository groups or source roots.
- `settings/board-lanes.md`: before you touch the board lanes or their page.
