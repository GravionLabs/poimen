# Crates

Read before you move code between the crates or add a path that two installations could share.

- `default-members` cover all crates, so a plain `cargo nextest run` in `src-tauri` runs everything.
- `poimen-core` is free of Tauri, so the app, the server and the console can share it.
  What needs a `Backend` stays in thin modules of the app crate that re-export core; Tauri commands stay there too.
- The build-time channel (`POIMEN_CHANNEL`: `stable`, or `rc` for pre-releases) names every path that two installations could share (`Channel::named`).
  A new such path goes through it.
  `socket_path` ignores a `POIMEN_SOCKET` that is the other channel's default.
- The wire protocol, including the host protocol, is documented in `docs/protocol.md`.
- `poimen-link` is shared with the phone app, so it depends on no other poimen crate; `snow` keeps only the x25519, ChaChaPoly and BLAKE2s primitives of the two Noise patterns (fewer crates in a phone build).
- The Windows pipe transport of `poimen-client` has no I/O timeouts and no `shutdown`.
- The server has no Windows API crate and reaches Windows functions through system tools (`icacls`, PowerShell).
- `poimen-relay` (ADR 0037) depends on no other poimen crate, so it can be built and hosted alone.
  It uses rustls with `ring`, not aws-lc-rs, so a static Linux musl build needs only a C compiler for musl (`musl-tools`, or `CC_x86_64_unknown_linux_musl=gcc`), no cmake.
- Behind a reverse proxy the relay sees the proxy's address, so its limit of connections per IP counts the proxy, not the clients.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0040](../../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) "The session operation": sessions of scripted runs are one `poimen-client` operation, interactive, with JSON-line records.
- [ADR 0037](../../adr/0037-phone-app-and-relay.md): the relay joins outbound connections of machine and phone, holds no key that decrypts and keeps nothing on disk.
