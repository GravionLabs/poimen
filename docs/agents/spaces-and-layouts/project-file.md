# Project file

Read before you touch `.poimen/config.json`, setup, teardown, the workspace environment or the palette's project and detected entries.

## Project file

- Its schema and documentation are in `docs/project-config.*`.
- Loading is tolerant: it returns the config plus warnings.

## Setup, teardown and environment

- The server adds `POIMEN_ROOT_PATH`, `POIMEN_WORKTREE_PATH` and `POIMEN_SPACE` to every terminal; the client's `env` cannot override them.
  A teardown gets the same variables plus `POIMEN_BRANCH`.
- A teardown runs through `$SHELL -lc` with a 5 minute timeout and at most 1 MB of output.
- With `setupPolicy: "wait"` the setup writes `ok` or `fail` into a file in the temp directory, and the root command is typed only on `ok`.
  The wait ends after 30 minutes at most.
  The held command is stored with its terminal, and its removal is saved before it is typed: a crash there loses the command instead of starting two agents.

## Detected entries

- Detected scripts run without the hash trust, from a fresh detection and on the local disk only.
  A `commands[]` entry of the same name hides the detected one.
- A skill entry has an empty `argv` and is never run as a process: `/<name>` is sent to agents whose harness has `slashSkills`.
