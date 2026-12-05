# poimen commands

- `poimen ls [--json]`: spaces, tabs, terminals and agent status.
- `poimen status <terminal> [--json]`: one terminal.
- `poimen new <space> [--name <n>] [-- cmd..]`: a new terminal in a space (id or exact name); prints its id.
- `poimen space new <dir> [--name <n>] [--trust|--without-commands]`: a new space. A project file with untrusted commands exits 1 with the commands and their hash; `--trust` runs them, `--without-commands` skips them. Ask the user before you pass `--trust`.
- `poimen space rename <space> <name>`, `poimen space close <space> [--yes]`.
- `poimen tab new|rename|close|split|focus`: tabs and splits.
- `poimen send <terminal> [--enter] <text..>`: types the text as it is.
- `poimen prompt <terminal> <text..>`: prompts the agent; exit 1 while it works or is blocked.
- `poimen attach [--control [--takeover]] <terminal>`: interactive; not for agents.

Exit codes: 0 done, 1 failure, 2 usage.
