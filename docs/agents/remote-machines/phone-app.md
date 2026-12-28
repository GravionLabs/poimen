# Phone app

Read before you touch `mobile/`: the phone app, its pairing and its sessions through the relay.
Setup and build are in `mobile/README.md`; the decisions in [ADR 0037](../../adr/0037-phone-app-and-relay.md).

- The phone learns of the user's confirmation only by a session the machine accepts: an unconfirmed key gets its stream closed without an answer, so the app tries a session every 2 s until the offer ends, when the server drops the pending request too.
- `pair_as_device` returns once the device sent its last message, before the server read it: a test confirms only after `DevicePairRequested`, or `device.pair.confirm` finds no pairing.
- Cancelling a pairing is local, as removing a machine is: the server takes nothing from a device it has not paired, so it cannot be told.
  A request it shows already can still be confirmed there, and the machine then lists a phone that does not know it; the views and the guide say to refuse it there.
- The core gives the next attempt as a point in time: the views read the whole list again at every change of any machine, and a countdown from the remaining time would start over each time.
- `mobile/src-tauri` is a member of the workspace of `src-tauri` but no default member: `tauri build` of the desktop app builds every default member with `tauri/custom-protocol`, and with it the phone crate's `generate_context!` needs the built phone frontend, which the desktop release never builds.
  Plain `cargo test` skips it; run `cargo test -p poimen-mobile`.
  A debug build without `custom-protocol` embeds no frontend, so it needs no built phone frontend.
- TLS trusts Mozilla's roots (`webpki-root-certs`), not the system store: Rust cannot read Android's store, and the same code then runs on iOS.
- The webview cannot reach the app-internal `device-key` plugin of the key store: Tauri's ACL refuses every command of a plugin without a permission manifest before its handler runs, and the handler refuses what passes.
  Never give the plugin a permission or name it in a capability: its `load` answers with the private key.
- Only a key lost for good counts as unreadable (`KeyPermanentlyInvalidatedException`, `AEADBadTagException`, a missing alias, a foreign file); any other Keystore failure may pass (keystore2 restarts) and is an error the start retries, or one hiccup would replace the key and lose every pairing.
  `UnrecoverableKeyException` is not lost for good: since Android 12 `KeyStore.getKey` answers `KEY_NOT_FOUND` with `null` and wraps every other keystore2 error in it, `BACKEND_BUSY` and `SYSTEM_ERROR` included; `store` deletes the alias only for an invalidated key for the same reason.
  A lost key makes no new key at start: the machines show "pair again", and the next pairing makes the key.
- Keychain items outlive an uninstall on iOS, so a reinstalled app finds the old key with an empty `machines.json`; it is kept, since a key without paired machines opens nothing a machine did not grant, and the machine's device list can revoke it.
- `machines.json` stays in backups (`allowBackup`): it holds no secret, and restored without its key it shows its machines as "pair again".
- `cargo check --target aarch64-linux-android` outside `tauri android` needs the NDK's compiler for `ring`: `CC_aarch64_linux_android=$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android24-clang` and `AR_aarch64_linux_android` set to `llvm-ar` beside it.
  An Apple target does not check off a Mac (the C parts of Tauri's dependencies): check the Keychain binding alone, in a crate with only `security-framework`.
- The specs compile components with JIT and without the signal-input transform: `@Input` and `@Output` decorators, not `input()` and `output()`, in what a spec binds.
- Vitest keeps transformed modules between runs (`fsModuleCache`), keyed by the source of the module only, and a `templateUrl` is inlined at that transform.
  A change to a component's `.html` alone reaches a spec only with `vitest run --no-fsModuleCache` (or after `--clearCache`); until then the spec renders the old template.
- An emulator reaches a relay on the computer's loopback through `adb reverse tcp:<port> tcp:<port>`, so server and phone use one relay URL.
- Removing a machine is local and does not revoke (owner decision 2026-12-27); the device key stays, as it is the one of every pairing.
  So pairing a removed, not revoked phone again is accepted before any confirmation, and the machine's `device.pair.confirm` fails with "this key is already paired".
- The server gives no reason for a refusal, so "no longer accepts this phone" is inferred from a WebSocket the relay closed in order before the first answer, three times in a row.
  The server does the same with too many sessions, and the relay when the machine goes away in that moment: hence the count, and attempts that go on.
  A broken connection is an error of the socket, not a close, and does not count.
- A machine takes two sessions: a connection that sent `events.subscribe` carries only events and reads nothing more, so `ping` and the lists go over the other one.
  The heartbeat follows the quieter session (WebSocket pings and pongs of the relay count), and a ping goes on both, a WebSocket ping on the subscribed one, which reads no request: a half-open events session is closed even while the other one answers.
- The webview listens only after the first lists may have arrived, so the core keeps the last lists and the status events since the last `terminal.list` (one per terminal) and a view applies them once before what it got meanwhile.
- `agent.status_changed` carries no `question`, only `terminal.list` does: the core asks the terminal list again on every `blocked` status, and a view keeps the list's question while the agent stays `blocked`.
- A device cannot read its own `allow_approvals` (`device.*` is local-only): the phone learns it from the `not_allowed` refusal of a permission answer and forgets it on the next connection (owner decision 2026-12-18).
  The views key it to the core's connection count, not to a status they saw: a webview paused in the background handles the queued changes after the reconnect and reads only `connected`.
- Notifications come from the Rust core, not the webview: a webview in the background is paused, the core's connections are not.
  The app counts as hidden from the window's `Suspended` (Android `onPause`, iOS `applicationWillResignActive`) to its `Resumed`, so a permission dialog over the app counts as hidden too.
- `tauri-plugin-notification` brings a boot receiver that restores scheduled notifications; the app's manifest removes it and `RECEIVE_BOOT_COMPLETED` (`tools:node="remove"`): the app schedules none and starts nothing without the user.
- The background service is of type `specialUse` (owner decision 2026-12-19): `dataSync` is limited to 6 h a day from Android 15, and Google Play reviews the subtype text of the manifest.
  Android refuses to start a foreground service from the background, so the core starts it at app start, when the activity is in front, or from the settings switch.
