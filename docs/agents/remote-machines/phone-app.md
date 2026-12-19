# Phone app

Read before you touch `mobile/`: the phone app, its pairing and its sessions through the relay.
Setup and build are in `mobile/README.md`; the decisions in [ADR 0037](../../adr/0037-phone-app-and-relay.md).

- The phone learns of the user's confirmation only by a session the machine accepts: an unconfirmed key gets its stream closed without an answer, so the app tries a session every 2 s until the offer ends, when the server drops the pending request too.
- `pair_as_device` returns once the device sent its last message, before the server read it: a test confirms only after `DevicePairRequested`, or `device.pair.confirm` finds no pairing.
- `mobile/src-tauri` is a member of the workspace of `src-tauri` but no default member: `tauri build` of the desktop app builds every default member with `tauri/custom-protocol`, and with it the phone crate's `generate_context!` needs the built phone frontend, which the desktop release never builds.
  Plain `cargo test` skips it; run `cargo test -p poimen-mobile`.
  A debug build without `custom-protocol` embeds no frontend, so it needs no built phone frontend.
- TLS trusts Mozilla's roots (`webpki-root-certs`), not the system store: Rust cannot read Android's store, and the same code then runs on iOS.
- The specs compile components with JIT and without the signal-input transform: `@Input` and `@Output` decorators, not `input()` and `output()`, in what a spec binds.
- An emulator reaches a relay on the computer's loopback through `adb reverse tcp:<port> tcp:<port>`, so server and phone use one relay URL.
- A machine takes two sessions: a connection that sent `events.subscribe` carries only events and reads nothing more, so `ping` and the lists go over the other one; its heartbeat covers both.
- The webview listens only after the first lists may have arrived, so the core keeps the last lists and the status events since the last `terminal.list` (one per terminal) and a view applies them once before what it got meanwhile.
