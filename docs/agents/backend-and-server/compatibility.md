# Compatibility with the last release

Read before you change `poimen-protocol`, `poimen-pty-host` or what a server update must keep.

ADR 0009 promises that a server update keeps the terminals, and the app may talk to a server one release behind.
CI job `previous-release` checks both against the latest stable tag with `poimen-server/tests/it/previous_release.rs`.
A local `cargo test` skips these tests; to run them, build a worktree of the tag and set the `POIMEN_PREVIOUS_*` variables of the job.

- A break is allowed only as a `PROTOCOL_VERSION` step that the app handles as `Incompatible` (the user restarts the server after a confirmation); say so in the pull request.
- The client test expects the protocol that `poimen-server/tests/fixtures/release-protocols.json` has for the last tag, so a step needs no edit.
  The release commit that adds a row lands on `main`, and `release/next` has it only once the release is carried there, so the test also reads the table of the tagged checkout.
- A change of the host protocol must keep the new server able to adopt the old host.
  A break needs a `host_version` step, and the server must then refuse the older host and list its terminal as not surviving (`survives_restart`).
- A release more than one behind is not covered.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0009](../../adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md): server updates keep terminals.
