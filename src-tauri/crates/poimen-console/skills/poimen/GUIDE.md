# poimen

poimen coordinates AI coding agent sessions. `poimen-server` owns spaces, tabs and terminals; the `poimen` binary and the app are clients of it. Inside a poimen terminal `POIMEN_SOCKET` and `POIMEN_TERMINAL_ID` name the server and your own terminal.

## Rules

- The server owns the state. Read it with `poimen ls --json` and `poimen status <terminal> --json`; do not keep your own copy.
- Closing a view never ends a terminal. Do not close a space, tab or terminal with a running agent unless the user asked (`--yes`).
- `poimen send` types text as it is; `poimen prompt` prompts an agent and is refused while it works or is blocked.
- Writes to another space of the user need their confirmation in the app. Your own space is free.

## Where to go next

Read one reference when the task needs it:

- `poimen skills get poimen --reference commands`: spaces, tabs, terminals, sending text, waiting, reading, closing and the agent log.
- `poimen skills get poimen --reference sessions`: run one agent session and wait for its end.
- `poimen skills get poimen --reference mcp`: the MCP server `poimen mcp` and its tools.

`poimen skills get poimen --full` prints this guide and all references at once.
