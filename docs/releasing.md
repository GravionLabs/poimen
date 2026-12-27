# Releasing: code signing

## macOS: signing and notarization

The macOS installer (`.dmg` and the `.app` inside it, Apple Silicon only) is signed with a Developer ID
Application certificate and notarized by `release.yml` (#45). Tauri signs the app and its sidecars
(`poimen-server`, `poimen-pty-host`, `poimen`, and the `-rc` variants) with the hardened runtime, which notarization
requires; no entitlements file is needed because the binaries use no JIT, unsigned memory or library injection.
The one exception is `srt` (compiled JavaScript), a release asset outside the app: the `srt` job signs it with the JIT
entitlements of `scripts/srt-entitlements.plist` and notarizes it.
This is separate from the updater key (see [updater.md](updater.md)).

## Secrets

Secrets of the environment `signing` (Settings, Environments), see [Environments](#environments):

| Secret | Content |
| --- | --- |
| `APPLE_CERTIFICATE` | the Developer ID Application certificate with its private key, exported as `.p12`, base64 (`base64 -i cert.p12`) |
| `APPLE_CERTIFICATE_PASSWORD` | the password of that `.p12` |
| `APPLE_SIGNING_IDENTITY` | e.g. `Developer ID Application: Name (TEAMID)` |

Notarization, one of:

- Apple ID: `APPLE_ID`, `APPLE_PASSWORD` (an app-specific password), `APPLE_TEAM_ID`.
- App Store Connect API key (preferred for CI): `APPLE_API_ISSUER`, `APPLE_API_KEY` (key id) and
  `APPLE_API_KEY_CONTENT` (the text of the `.p8` file; the workflow writes it to a temp file and sets
  `APPLE_API_KEY_PATH`). The API key wins when both are set.

Only `release.yml` reads these secrets, and it runs on a push to `main` and on a manual dispatch, never for a
pull request.

### Environments

`scripts/setup-environments.sh` creates both. They admit only `main` (stable releases) and `release/next` (the rc and
the release PR), so a run on any other branch gets no key:

| Environment | Secrets | Used by |
| --- | --- | --- |
| `signing` | `APPLE_*`, `TAURI_SIGNING_*` | the jobs of `release.yml` that sign; the run waits until the reviewer approves it once |
| `ci-app` | `CI_APP_ID`, `CI_APP_PRIVATE_KEY` | `release.yml` (version commits, issues, Homebrew), `release-branch.yml`, `renovate.yml` |

- Set these secrets only with `--env`, never for the repository: every branch can read a repository secret.
- `PROJECT_TOKEN` (scope `project` only) stays a repository secret, because `issues.yml` runs for every branch.
- A beta of another branch is built without the keys: unsigned, with a warning.

### One certificate and one API key for the team

The Developer ID Application certificate belongs to the team, not to an app: the same `.p12` and the same App Store
Connect API key sign and notarize every GravionLabs app. The `.p12`, its password and the `.p8` are kept in the
owner's password manager; the private key of the certificate and the `.p8` cannot be downloaded again.

### Rotation

- Certificate (valid for five years, or after a leak): generate a new private key and CSR (`openssl`, RSA 2048),
  create a new Developer ID Application certificate at developer.apple.com (Account Holder only), combine the `.cer`
  and the key into a password-protected `.p12`, then set `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD` and, when
  the name changed, `APPLE_SIGNING_IDENTITY` in every repository that signs (here with `--env signing`). Revoke the old certificate only after a
  leak: Gatekeeper can then reject the apps already signed with it.
- API key: create a new team key at App Store Connect (Users and Access, Integrations, Team Keys, role Developer),
  set `APPLE_API_KEY`, `APPLE_API_KEY_CONTENT` and `APPLE_API_ISSUER` (unchanged for the same team), then revoke the
  old key.
- Set a secret from a file without showing it: `base64 -i cert.p12 | gh secret set APPLE_CERTIFICATE --env signing` and
  `gh secret set APPLE_API_KEY_CONTENT --env signing < AuthKey_<id>.p8`.
- Check with an rc (`gh workflow run release.yml --ref release/next`): the job log says
  `macOS bundle will be signed and notarized (api-key)` and the verify step passes.

## Behavior

`scripts/macos-signing.sh plan` (tested by `scripts/macos-signing.test.sh`) decides per run:

- all secrets present: signed and notarized (the ticket is stapled to the app);
- a stable release (push to `main`) without a complete set: the job fails, so no unsigned stable release ships;
- an rc, a beta or a fork build without secrets: unsigned, with a `::warning::` log line; the app then needs the
  right-click Open workaround or `xattr -dr com.apple.quarantine`;
- signing secrets without notarization credentials: signed, not notarized, with a warning (an rc/beta only).

After the build `scripts/macos-signing.sh verify` runs `codesign --verify --deep --strict` on the app and on each
executable in `Contents/MacOS` (hardened runtime flag required), `spctl --assess --type execute` (Gatekeeper) and
`xcrun stapler validate`. The `.dmg` is attached to the GitHub release by the installers step like the other
installers; there is no x64 or universal build.

## Manual check

On a Mac that never ran the build: download the `.dmg` from the release, open it, copy the app, start it. No
Gatekeeper warning about an unidentified developer or an unverified app may appear
(`spctl --assess --type execute -vv /Applications/poimen.app` says `accepted`, `source=Notarized Developer ID`).

## Windows

The Windows installer and its executables are not signed (no Authenticode certificate), so SmartScreen warns on the
first start. `SHA256SUMS` and the build provenance attestation cover the Windows files.

## Draft until complete

The release or pre-release is created as a draft (`publish: "false"` of `gh-release`) and is never public before the
final `publish` job: the installers are attached to the draft, and `publish` runs only after every installer, server
archive, CLI package and the checksums succeeded. A macOS build whose signature check failed is therefore never
downloadable, and `releases/latest` keeps naming the previous release until then.

For a stable release the job `close-delivered` closes the delivered issues and shipped milestones after `publish`; a
release that stays a draft closes nothing.

After a failed run use "Re-run failed jobs" on the same run. The release id output is kept, the secrets are read again,
a re-run of the Release job leaves the existing draft a draft, and `publish` runs after the repaired jobs. Do not delete the draft and dispatch again: for a stable release the tag
exists and there is no dispatch on `main`. A left-over draft blocks nothing, it is only visible to maintainers.

When an asset job fails or times out, the run summary names the tag and says that the draft is kept.

## Timeouts and concurrency

Every job of `release.yml` sets `timeout-minutes` at about two to three times its longest good run, so a hung job fails
within the hour and "Re-run failed jobs" can follow at once. `scripts/workflow-timeouts.test.mjs` (run by the `ratchets`
job) fails on a job without one. The stable release (a push to `main`) has its own concurrency group, and the dispatches
of a branch share another: a dispatch never cancels a pending stable release. A run in progress is never canceled.

## A push without a change

A push to `main` whose tree equals the tree of the highest stable tag releases nothing, as when an empty release pull
request is merged (`release/next` holds nothing that `main` lacks). The workflow `Release` runs the checks and ends
green: no version or changelog commit, no tag, no GitHub release, no installers and no push to `release/next`. The
summary of the run says that there was nothing to release. `scripts/release-needed.mjs` decides this; when it cannot
read a tag or a tree, the run fails. rc and beta runs are not affected.

## A tag without a published release

A stable run can leave its tag behind with no published release: the run timed out or failed before the draft was
attached, or the draft was deleted. Then:

1. If the run is still there, use "Re-run failed jobs" on it; the tag and the draft are reused.
2. If no release can be finished, do not dispatch on `main` (refused). Record the version as skipped: one line in its
   section of `CHANGELOG.md` and one line in the list below. The tag stays, and its changes ship in the next version.

Merging an empty release pull request does not repair such a tag: it releases nothing when `main` still has the tree of
the tag.

Versions recorded as skipped:

- 0.75.0: not released, the build hung; its changes ship in 0.76.0. The tag `v0.75.0` stays.
