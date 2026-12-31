# Tests

A constant that is a wire value or a user-visible contract (a protocol version, a shortcut default) is tested with the literal written out, and the test says why it is frozen.

## Specs

The specs compile components with JIT and without the signal-input transform: `@Input` and `@Output` decorators, not `input()` and `output()`, in what a spec binds.
Vitest keeps transformed modules between runs (`fsModuleCache`), keyed by the source of the module only, and a `templateUrl` is inlined at that transform: a change to a component's `.html` alone reaches a spec only with `vitest run --no-fsModuleCache` (or after `--clearCache`).

## Test directories and processes

Read `tests/environment.md` before you write a test that creates files or a socket, or that starts a server, a PTY host or a process.
On Unix the variable `TEST_TMPDIR` moves the test directories for sockets from `/tmp` to a directory of your choice; `tests/environment.md` has its limits.

## Ratchets

On a merge conflict in a baseline, keep the lower counts and run `pnpm ratchets --prune`.
