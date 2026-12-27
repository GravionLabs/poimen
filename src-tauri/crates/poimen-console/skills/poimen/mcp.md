# poimen mcp

`poimen mcp` is a stdio MCP server. `poimen integration install claude|copilot|gemini` registers it with the agent's hooks.

Read tools: `whoami`, `list_spaces`, `list_terminals`, `get_terminal`, `read_terminal`, `wait_agent`, `read_agent`, `wait_any`, `list_runs`, `get_events`, `limit_state` (usage limits per account; call it before you start work, or after a refused `start_agent`).

Write tools: `start_agent`, `prompt_agent`, `start_shell`, `write_terminal`, `stop_terminal`, `create_space`, `report_done`. Your own space is free; any other space asks the user in the app. `request_grant` asks once for a scope of spaces and tools.

The confirmation of `start_shell` shows the command line, the `cwd` and each `env` variable as `NAME=value`. Its notice in the notification center shows the command line, the `cwd` and the variable names, never their values.

Every tool refuses a parameter it does not know and names it.

Start with `whoami`: `in_poimen: false` means the tools have no terminal of their own.
