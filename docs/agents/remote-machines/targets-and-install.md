# Targets and server install

Read before you touch which systems are a target, or install and update of the server from the app.

## Decisions

- [ADR 0013](../../adr/0013-install-poimen-server-on-a-machine-from-the-app.md): install `poimen-server` on a machine from the app, confirmed and checksum verified.
- [ADR 0035](../../adr/0035-windows-as-a-remote-machine.md): Windows is not a remote machine.

## Targets

- Linux x86_64 and aarch64 and macOS arm64 are targets with install from the app; an Intel Mac is refused.
  A release without the macOS archive fails at `SHA256SUMS`.
- Windows is not a target; the app on Windows as the ssh client works.
- The ssh command runs in the login shell, which must be POSIX.

## Install and update

- Preparing is read-only; nothing runs on the machine before the user confirms.
- A failed step removes the staging directory and keeps the old files.
- The console `poimen` is optional in the archive; without it an existing console stays.
- A server that is not on the non-interactive `PATH` is recorded as `serverPath` in the machine's entry and run by that path.
