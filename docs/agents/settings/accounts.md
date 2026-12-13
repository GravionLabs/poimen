# Accounts per agent

Read before you touch `accounts`, the Accounts page or the account of a start or resume.

- An entry with an unknown key is invalid, and the app and the server share the parser, so an import never writes one.
- The server checks the account in its own settings, not in the app's.
- The account lives as long as its agent: a `gone` report clears it, except the server's own exit for a hibernation.
  The app clears it again when a start typed nothing (cmd.exe).
- A resume uses the account kept on the terminal; an account removed from the settings fails the resume with the reason.
- An older server answers `unknown_method` to clearing the account, which is ignored.
- "Add account" writes the account last, so a failed step (directory, hook install) leaves none.
- It installs hooks but no MCP entry.
- The user logs in in a terminal of that account: poimen reads no credential.
  A login that does not start leaves the account added and says why.
- "Remove" never deletes the directory or its login, and a failed hook uninstall keeps the account.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0031](../../adr/0031-accounts-per-agent-provider.md): accounts per agent provider: a config directory per account, no token.
