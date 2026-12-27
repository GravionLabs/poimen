# poimen commands

- `poimen ls [--json]`: spaces, tabs, terminals and agent status.
- `poimen status <terminal> [--json]`: one terminal.
- `poimen new <space> [--name <n>] [-- cmd..]`: a new terminal in a space (id or exact name); prints its id.
- `poimen space new <dir> [--name <n>] [--trust|--without-commands]`: a new space. A project file with untrusted commands exits 1 with the commands and their hash; `--trust` runs them, `--without-commands` skips them. Ask the user before you pass `--trust`.
- `poimen space rename <space> <name>`, `poimen space close <space> [--yes]`.
- `poimen tab new|rename|close|split|focus`: tabs and splits.
- `poimen send <terminal> [--enter] <text..>`: types the text as it is.
- `poimen prompt <terminal> <text..>`: prompts the agent; exit 1 while it works or is blocked.
- `poimen wait <terminal>.. [--timeout <s>] [--json]`: waits for the first of the terminals to be `done`, `error`, `blocked` or `gone` and prints which. Without `--timeout` it has no end. Exit: 0 done, 4 error, 5 connection lost, 7 blocked, 8 gone, 9 timeout; 1 failure, 2 usage.
- `poimen read <terminal> [--lines <n>] [--json]`: the last 50 lines (at most 500) of its screen. `poimen read <terminal> --agent [--json]`: the last message of its agent.
- `poimen close <terminal> [--yes]`: closes one terminal; `--yes` when an agent runs, only if the user asked or you started it.
- `poimen attach [--control [--takeover]] <terminal>`: interactive; not for agents.

Exit codes: 0 done, 1 failure, 2 usage; `wait` has more, above.

`poimen agent-log [--since <time or duration>] [--caller <terminal>] [--space <id or name>] [--json]` prints what agents wrote through `poimen mcp` and who or what allowed it, with confirmations and grants. It reads this computer only.
