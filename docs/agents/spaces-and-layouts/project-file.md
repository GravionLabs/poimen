# Project file

## Project file

- Its schema and documentation are in `docs/project-config.*`.
- Loading is tolerant: it returns the config plus warnings.

## Setup, teardown and environment

- The server adds `POIMEN_ROOT_PATH`, `POIMEN_WORKTREE_PATH` and `POIMEN_SPACE` to every terminal; the client's `env` cannot override them.
  A teardown gets the same variables plus `POIMEN_BRANCH`.
- With `setupPolicy: "wait"` the setup writes `ok` or `fail` into a file in the temp directory, and the root command is typed only on `ok`.

## Detected entries

- Detected scripts run without the hash trust, from a fresh detection and on the local disk only.
- A skill entry has an empty `argv` and is never run as a process: `/<name>` is sent to agents whose harness has `slashSkills`.
