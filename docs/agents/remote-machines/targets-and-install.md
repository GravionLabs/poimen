# Targets and server install

## Decisions

- [ADR 0013](../../adr/0013-install-poimen-server-on-a-machine-from-the-app.md)
- [ADR 0035](../../adr/0035-windows-as-a-remote-machine.md): rejected.

## Targets

- Linux x86_64 and aarch64 and macOS arm64 are targets with install from the app; an Intel Mac is refused.
  A release without the macOS archive fails at `SHA256SUMS`.
- The app on Windows works as the ssh client.
- The ssh command runs in the login shell, which must be POSIX.

## Install and update

- Preparing is read-only; nothing runs on the machine before the user confirms.
- The console `poimen` is optional in the archive; without it an existing console stays.
- A server that is not on the non-interactive `PATH` is recorded as `serverPath` in the machine's entry and run by that path.
