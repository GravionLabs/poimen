# poimen mcp

`poimen mcp` is a stdio MCP server. `poimen integration install claude|copilot|gemini|codex|opencode` registers it together with the agent's hooks (Claude Code in `~/.claude.json`, Copilot CLI in `~/.copilot/mcp-config.json`, Gemini CLI in `~/.gemini/settings.json`, Codex CLI in `~/.codex/config.toml`, opencode in `~/.config/opencode/opencode.json` or `opencode.jsonc`).

Read tools: `whoami`, `list_spaces`, `list_terminals`, `get_terminal`, `read_terminal`, `wait_agent`, `read_agent`, `wait_any`, `list_runs`, `get_events`, `limit_state`, `list_repositories`, `read_run`.

Write tools: `start_agent`, `prompt_agent`, `start_shell`, `write_terminal`, `stop_terminal`, `create_space`, `report_done`, `request_grant`, `revoke_grant`, `record_run`.

Call `limit_state` (usage limits per account) before you start work, or after a refused `start_agent`.

`prompt_agent` types only text a reader can see:

- A control character other than newline and tab is refused, and so is an invisible format character (Unicode category Cf), except U+200D inside an emoji. The error names it as `U+XXXX` with its position; send the text again without it.
- A text whose first non-space character is `!` is always refused (shell mode).
- A slash command (`/…`) is typed unchanged.

When the user is asked in the app:

- In your own space, `start_agent` without `worktree`, `start_shell`, `prompt_agent` and `stop_terminal` just run.
- In another space they ask. `request_grant` asks once for a scope of spaces and tools; `revoke_grant` ends it.
- `write_terminal` asks every time, also in your own space and under a grant, except in a terminal you started with `start_shell`.
- `create_space` asks, also from your own space. A directory that already has a space is returned unchanged without a question.
- `start_agent` with `worktree` asks in every space, your own too, unless the user allowed agents on new worktrees or a grant with `worktrees` covers it.
- The user can allow starts in other spaces: then `start_shell`, `start_agent` without `worktree` and `create_space` do not ask.
- A worker you started on a new worktree or in another space without a question you prompt and stop without one.

The confirmation of `start_shell` shows the command line, the `cwd` and each `env` variable as `NAME=value`. Its notice in the notification center shows the command line, the `cwd` and the variable names, never their values.

Every write, question and grant is recorded in the server's `agents.log` without the text; `poimen agent-log` prints it.

Every tool refuses a parameter it does not know and names it.

Start with `whoami`: `in_poimen: false` means the tools have no terminal of their own.
