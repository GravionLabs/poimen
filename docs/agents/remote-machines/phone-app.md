# Phone app

Read before you touch `mobile/`: the phone app, its pairing and its sessions through the relay.
Setup and build are in `mobile/README.md`; the decisions in [ADR 0037](../../adr/0037-phone-app-and-relay.md).

- The phone learns of the user's confirmation only by a session the machine accepts: an unconfirmed key gets its stream closed without an answer, so the app tries a session every 2 s until the offer ends, when the server drops the pending request too.
- `pair_as_device` returns once the device sent its last message, before the server read it: a test confirms only after `DevicePairRequested`, or `device.pair.confirm` finds no pairing.
- `mobile/src-tauri` is a member of the workspace of `src-tauri`, so `cargo test` there runs it; a debug build without `custom-protocol` embeds no frontend, so it needs no `mobile/dist`.
- TLS trusts Mozilla's roots (`webpki-root-certs`), not the system store: Rust cannot read Android's store, and the same code then runs on iOS.
- The specs compile components with JIT and without the signal-input transform: `@Input` and `@Output` decorators, not `input()` and `output()`, in what a spec binds.
- An emulator reaches a relay on the computer's loopback through `adb reverse tcp:<port> tcp:<port>`, so server and phone use one relay URL.
