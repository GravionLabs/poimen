# ADR 0031: Accounts per agent provider

- Status: Accepted (owner decision 2026-12-17)
- Not built: Codex accounts (CODEX_HOME); Feature #2150.
- Date: 2026-12-06
- Issues: #1350, Feature #1349; implementation #1351 and #1602
- Relates to: [ADR 0005](0005-github-views-and-agent-harnesses.md) (no stored token), [ADR 0008](0008-remote-machines-over-ssh.md) (no stored secret), [ADR 0014](0014-hibernate-idle-agents.md) (resume of a session), [ADR 0030](0030-azure-devops-access-and-source-roots.md) (the same "the CLI holds the login" rule)

## Context

Every harness runs with the user's single login.
`poimen-core/src/usage.rs` reads the Claude credentials from `CLAUDE_CONFIG_DIR` for the usage endpoint, but nothing lets the user pick an account: a terminal of poimen gets whatever the CLI finds by default.
A user with a work and a personal account, or two subscriptions, cannot run both in poimen, and cannot see the limits of the one they are not using.

Other tools solve this by giving each account its own configuration directory and launching the CLI with an environment variable that points at it.
poimen should do the same and not invent a second credential store.

## Decision

### An account is a directory the CLI already supports

A named account is a pair of a name and a configuration directory.
The directory is the one the CLI itself reads for its login and its settings; poimen names it and points the CLI at it at launch, through the environment variable of that CLI:

| CLI | Variable | Holds per directory | Shared by default |
|---|---|---|---|
| Claude Code | `CLAUDE_CONFIG_DIR` | `.credentials.json` (login), `settings.json` (hooks, permissions, env), `.claude.json`, sessions, plugins, skills under `skills/` | nothing outside the directory |
| Codex CLI | `CODEX_HOME` (default `~/.codex`) | `config.toml`, `auth.json` where the file store is used (otherwise the OS keychain), `hooks.json`, sessions, logs, skills | nothing outside the directory; project `.codex/` layers are read from the repository |

The check per CLI is a reading of the CLI's documentation, not a test run by poimen; the implementation (#1351, #1602) confirms it on a real login before an account is offered.
Two points are not settled by the reading and must be confirmed there: whether Claude Code reads hooks or skills from a second directory when `CLAUDE_CONFIG_DIR` is set, and whether a Codex keychain login is one entry for all `CODEX_HOME` values.
Until they are, poimen treats each account directory as complete and does not share anything between accounts.

What is shared (hooks, MCP configuration, skills) is therefore decided per account, not by a link or a copy:

- **Hooks.** poimen installs its hooks into each account directory it manages (see below), so each account has its own entry.
- **MCP configuration.** The `poimen mcp` entry is written per account directory, by the same install as the hooks.
- **Skills.** Not managed by poimen. A user who wants the same skills in two accounts copies or links them; poimen does not.

### Launch

The account is a field of the terminal's launch, not of a harness setting.
`poimen-server` sets the variable in the environment of the terminal's process and of nothing else.
The account name is stored in the server's state for the space or the terminal; the directory is stored in the user's settings next to it.
A terminal without an account runs as today, with no variable set.

### Hook installation per account directory

- The existing install (`claude.rs` `install`/`uninstall`/`status`, `src-tauri/src/hooks.rs`) takes the settings file path as a parameter already; per account it runs with `<account-dir>/settings.json` (Claude) or `<account-dir>/hooks.json` (Codex) as that path.
- Each account's entries keep the marker comment of the channel (`# poimen-agent-hook`, `# poimen-rc-agent-hook`), so the install and removal of one account never touch another.
- The Settings view shows one row per account in the hooks table; its action is the existing `installAction`.
- An account directory that does not exist yet is created by the install only after the user confirms it; poimen never creates a login.

### Limits per account

Two sources, both read with the account's own login:

- **The usage endpoint** (`https://api.anthropic.com/api/oauth/usage` for Claude, as in `usage.rs`).
  The request takes the token from the credential file of the account's directory, in the same process and call as today, and the result is cached per account name.
- **`rate_limit_event`** from the agent's own stream, as in #1508 and #1509, for the limit that a running session reports.
  The event is tagged with the terminal's account, so it updates only that account's numbers.

Replaces #985 (closed as not planned); see the decision of 2026-12-04 in the issue.

### Security rule

poimen does not read, copy, move, write, print or log a credential file or keychain entry of any CLI.
The directory is passed to the CLI as a path; the CLI reads its own login.
The one exception is the usage request in the first bullet above, where the token is read by the code that already exists in `usage.rs`; this ADR does not widen it to other uses, and the request sends the token only to the usage endpoint.
poimen stores the account name and the directory path, never a token, a login or a key (ADR 0005, ADR 0008).
A login is started by the user in the CLI itself (`claude`, `codex login`), never by poimen.

## Consequences

- Accounts add one field to the launch of a terminal and one table row per account; no new credential store and no new network endpoint.
- Hooks and MCP entries are written once per account directory, so an account that is not set up shows a missing install in the hooks table, as an agent without hooks does today.
- A CLI that does not support a directory variable is not offered as an account source; only Claude Code and Codex are in scope, as the issue states.
- Hibernation (ADR 0014) resumes a session with the account of its terminal, because the variable is part of the terminal's launch.

## Alternatives considered

- **Copy or link the credential file into a poimen directory.** Rejected: poimen would read and write a credential, which the security rule forbids.
- **One account per space, set in the space's settings.** Rejected for now: a terminal is the unit that holds a login, and a space can hold terminals of two accounts.
- **Store a token in poimen per account.** Rejected: ADR 0005 and ADR 0008 keep the secret with the CLI.
