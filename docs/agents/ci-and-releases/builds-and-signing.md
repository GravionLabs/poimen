# Builds and signing

Read before you touch sidecars, the server archive, the `poimen://` scheme, the portable build or macOS signing.

## Sidecars

- The sidecars are prepared by a TypeScript script run by Node, so Windows needs no bash.
- `agent-scripts` is built from the tag in `Cargo.lock`, so a Renovate bump updates library and binary together.
- For `pnpm tauri dev`, run `scripts/prepare-sidecar.sh --dev` once, or the app does not find `agent-scripts` beside it.

## srt

- A `bun build --compile` binary loads `bunfig.toml` (with `preload`) and `.env` of its working directory unless both are turned off at build time; `srt` starts in agent worktrees, so that would be code outside the sandbox.
- `strip` turns it into plain Bun (`srt --version` then prints Bun's version).
- The Linux builds need glibc: Bun's musl build needs libstdc++ and does not run on glibc hosts.
- It is in no package and not in the server archive (ADR 0044: size); it is only a release asset.
- The Bun license in the asset is fetched from the tag of the Bun that builds, so a Bun update needs no copy in the repository.

## The `poimen://` scheme

- The bundler registers it from `plugins.deep-link` in `tauri.conf.json`; the app never registers it at runtime, or a debug build and the AppImage would take the links from the installed app.
- The rc overlay empties the list: with both apps installed the last one would own the scheme, and its uninstall would remove it for the stable app.
- Tauri and the updater restart the app with its old arguments, so the link that started it is taken out of them (`restart_env`); otherwise its dialog opens again after an update.

## Portable build

- `pnpm portable` is for local use only: no updater, no `PATH` entry, no hooks install, no `.app` bundle on macOS.
- It is a release build with the identifier of the stable app: on Windows and Linux it hands over to a running installed poimen and ends.

## macOS signing

- Tauri signs every `externalBin`, so no list is needed; bare binaries of the server archive are signed separately (`macos-signing.sh sign-binaries`).
- A stable release without the `APPLE_*` secrets fails; rc, beta and fork builds are unsigned with a warning (docs/releasing.md).

## TestFlight of the phone app

The workflow is `testflight.yml`; its scripts are tested with stubs of the Apple tools.

The IPA is signed twice: the export signs with Apple's cloud-managed certificate, then `export.sh` signs again with the team's own Apple Distribution certificate.
The name of the certificate has a letter with an accent, which codesign writes into the designated requirement in another Unicode normalization than the certificate holds; App Store Connect rejects that (error 90035).
A cloud-managed certificate cannot sign again.
So an App Store profile made with the own certificate is a secret too.

Once, at Apple: the App ID `dev.gravionlabs.poimen.mobile`, the app record in App Store Connect, an API key that may upload builds (the team's TestFlight key, not the notarization key), and an App Store Connect profile "Poimen App Store" for that App ID with the own distribution certificate.
The certificate and the profile run out after a year.

| Secret | Content |
| --- | --- |
| `IOS_ASC_KEY_ID`, `IOS_ASC_ISSUER_ID`, `IOS_ASC_KEY_CONTENT` | the API key: its id, the issuer id, the text of the `.p8` |
| `APPLE_TEAM_ID` | the team id |
| `IOS_DISTRIBUTION_P12_BASE64`, `IOS_DISTRIBUTION_P12_PASSWORD` | the `.p12` of the distribution certificate (legacy format), base64, and its password |
| `IOS_PROFILE_PHONE_BASE64` | the profile "Poimen App Store", base64 |

They are secrets of the `signing` environment of this repository, so only a run of `main` or `release/next` reads them, after the approval:
`gh secret set <NAME> --env signing`.
The values are in the owner's 1Password item `Apple-App-Store-iOS (GravionLabs)`; all but the profile are the ones nixe uses, the API key among them (a key belongs to the team, not to an app).
