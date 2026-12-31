# Tests

A constant that is a wire value or a user-visible contract (a protocol version, a shortcut default) is tested with the literal written out, and the test says why it is frozen.

## Tauri in a spec

A spec provides the fake bridge and does not mock a module of `@tauri-apps` (ratchet `tauri-module-mocks`).

```ts
const tauri = new FakeTauriBridge(); // src/testing/fake-tauri-bridge.ts
beforeEach(() => tauri.reset());
TestBed.configureTestingModule({ providers: [{ provide: TauriBridge, useValue: tauri }] });

tauri.answer("scripts_list", () => list); // a thrown error rejects the call
tauri.emit("scripts", { dir: "/work/app" });
expect(tauri.calls("scripts_list")).toEqual([{ dir: "/work/app" }]);
```

## Test directories and processes

Run the Rust tests with `node ../scripts/gate.mjs test-dirs cargo nextest run` (from `src-tauri/`): it fails when they leave a directory behind.
Read `tests/environment.md` before you write a test that creates files or a socket, or that starts a server, a PTY host or a process.
On Unix the variable `TEST_TMPDIR` moves the test directories for sockets from `/tmp` to a directory of your choice; `tests/environment.md` has its limits.

## Ratchets

On a merge conflict in a baseline, keep the lower counts and run `pnpm ratchets --prune`.
