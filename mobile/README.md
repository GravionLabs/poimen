# poimen phone app

The phone app of [ADR 0037](../docs/adr/0037-phone-app-and-relay.md): it pairs with a machine and reaches it through a self-hosted relay, end to end with Noise.
Tauri 2 mobile, Angular and helix-ui; its Rust core in `src-tauri` uses `poimen-link` and the device messages of `poimen_relay::wire`.
The code is platform-neutral; `.github/workflows/mobile.yml` builds it for Android and iOS on pull requests that touch it.
The Android job keeps the Gradle wrapper distribution and dependencies in the GitHub Actions cache, keyed by the Gradle files of `src-tauri/gen/android`; a pull request restores what its own earlier runs saved.
Its APK build and Gradle tests run through `scripts/retry-download.sh`: a refused download (e.g. a 429 of Maven Central) runs the command again, at most twice more, 60 seconds apart.

## What it does

- **Views:** the machines, the settings and the pairing each sit in the mobile shell of helix-app with grouped lists; settings and pairing go back with the button at the top left or a swipe from the left edge.
  On Android, `MainActivity` keeps the web view inside the system bars and above the keyboard.
- **Pairing:** scan the QR code of `poimen devices pair` (or of the app's Devices settings), or paste its `poimen-pair:` link.
  The app connects to `/v1/device` of the offer's relay with the session id `pair:<offer id>`, runs the pairing handshake, shows the six-digit check code and waits until the user confirms on the machine or the offer ends, with the time left.
  *Cancel* ends the handshake or the wait on the phone, which then keeps no machine, whatever the machine answers later.
  Nothing is sent to the machine: a request it shows already has no access and goes when the user refuses it or the offer ends.
- **Sessions:** per paired machine a Noise `IK` session over the relay with a random session id, `ping` for the server's version, a ping after 15 s of silence and the end of a connection silent for 45 s, and reconnects with a doubling delay capped at 60 s that never gives up until the machine is removed; the list counts down to the next attempt.
- **Spaces and agents:** per machine its spaces with their terminals, each agent's status and last message, from `space.list` and `terminal.list`; `agent.status_changed` changes an agent at once, any other event the server shows a device has the list asked again.
  Blocked agents come first, failed ones next, the rest in the machine's order.
  A machine that cannot be reached stays listed, marked *Unreachable* with when it was last seen and its last known spaces.
  A machine that closes three new sessions in a row without an answer is marked *This machine no longer accepts this phone*; the attempts go on.
- **Removing:** *Remove*, after a confirmation, deletes the machine's entry from `machines.json`, ends its connection and drops what the phone knew of it.
  The device key stays, and nothing is sent to the machine: it does not revoke the phone, which the user does on the machine.
- **Notifications:** while the app is hidden, an agent that turned *blocked* or *done* raises a local notification naming the agent, its terminal, space and machine, never its message or question.
  No push service is involved: the notification is made on the phone from what its session with the machine brought.
  Starting the app notifies nothing; after a reconnect, what changed meanwhile is notified.
  On Android, *Stay connected in the background* (Settings, off by default) keeps the connections in a foreground service with an ongoing notification until the app is closed; iOS notifies while the app is active or in its short background time.
  With the app closed nothing reaches the phone: the machine's `notify.blocked` and `notify.done` run a command or post to a URL.
- **Keys:** the device key sits behind `DeviceKeyStore`; until the platform key store (#2267) it lives in memory only, so a restart of the app needs pairing again.
  The list of paired machines (`machines.json` in the app's data) holds no secret.

## Setup of the build machine

1. JDK 17 (`JAVA_HOME`): the Gradle of the generated project does not run on a newer one.
2. The Android SDK (`ANDROID_HOME`) with Platform-Tools, Build-Tools, a platform and the NDK 29 (`NDK_HOME`, side by side, e.g. `$ANDROID_HOME/ndk/29.0.14206865`); for an emulator also the Emulator and an x86_64 system image.
   Gradle installs a missing platform or Build-Tools on the first build.
3. The Rust targets of the toolchain of `rust-toolchain.toml`: `rustup target add aarch64-linux-android x86_64-linux-android` (a build without `--target` also needs `armv7-linux-androideabi` and `i686-linux-android`).
4. `pnpm install` at the root of the repository: `mobile` is a member of the pnpm workspace.

TLS is `rustls` with `ring` and Mozilla's roots (`webpki-root-certs`): no OpenSSL, so the NDK needs no `ranlib` workaround.

## Build and run

From `mobile/`:

- Debug APK for the emulator: `pnpm tauri android build --debug --apk --target x86_64`; the APK is `src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk`, installed with `adb install -r <apk>`.
- With the dev server: `pnpm tauri android dev` on a running emulator or a device over USB.
- Frontend alone: `pnpm start`, `pnpm test`, `pnpm check`, `pnpm build`.
- Rust: `cargo test -p poimen-mobile` in `../src-tauri` (the crate is a member of that workspace).

`src-tauri/gen/android` is the project of `pnpm tauri android init` and is committed; run init again only to regenerate it.

iOS builds on a Mac with Xcode only: `pnpm tauri ios build --debug --target aarch64-sim` for the simulator, unsigned.
`src-tauri/gen/apple` is committed, without a team id: a signed build takes the team from `APPLE_DEVELOPMENT_TEAM`.

## TestFlight

`.github/workflows/testflight.yml` is started by hand (Actions > TestFlight > Run workflow) on `main` or `release/next`; GitHub offers the start only once the file is on `main`.
The `upload` job waits for the approval of the `signing` environment, signs, exports and uploads; a pull request or a run on another branch only archives.
The build number is the run number, and App Store Connect takes each number once: re-run only a failed upload, else start a new run.
Once App Store Connect has processed the build, it shows in the TestFlight app of an invited tester; install it from there.

The secrets and the steps at Apple: `docs/releasing.md`, "TestFlight of the phone app".

## Trying it against a local machine

The emulator reaches the computer's `127.0.0.1` through `adb reverse`, so one relay URL works for the server and the phone:

1. Start a relay: `poimen-relay --listen 127.0.0.1:8787 --token-file <file>`.
2. Point a `poimen-server` at it (`relay.url` `ws://127.0.0.1:8787` and `relay.tokenFile` in its user config) and run `poimen devices pair`.
3. `adb reverse tcp:8787 tcp:8787`, install and start the app, tap *Pair with a machine* and paste the printed link.
4. Compare the check codes and confirm on the machine; the machine then shows as connected with the server's version, its spaces and agents.

The app needs a current Android System WebView; this was checked on an x86_64 image of API 36.
