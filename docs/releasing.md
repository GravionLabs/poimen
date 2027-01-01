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

Secrets of the environments `signing-main` and `signing` (Settings, Environments), the same values in both, see
[Environments](#environments):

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

`scripts/setup-environments.sh` creates them. They admit only `main` (stable releases) and `release/next` (the rc and
the release PR), so a run on any other branch gets no key:

| Environment | Secrets | Used by |
| --- | --- | --- |
| `signing-main` | `APPLE_*`, `TAURI_SIGNING_*` | the jobs of `release.yml` that sign, on `main`; no approval, the merge of the release PR starts them |
| `signing` | `APPLE_*`, `TAURI_SIGNING_*`, `IOS_*` | the same jobs on `release/next`, and `testflight.yml`; the run waits until the reviewer approves it once |
| `ci-app` | `CI_APP_ID`, `CI_APP_PRIVATE_KEY` | `release.yml` (version commits, issues, Homebrew), `release-branch.yml`, `renovate.yml` |

- Set these secrets only with `--env`, never for the repository: every branch can read a repository secret.
- `signing-main` relies on what reaches `main`. The GitHub App of `ci-app` bypasses the ruleset of `main`, and `ci-app`
  admits `release/next` without a reviewer (`release-branch.yml` needs it there): code on `release/next` that takes the
  app key can push to `main` and sign without an approval.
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
  the name changed, `APPLE_SIGNING_IDENTITY` in every repository that signs (here with `--env signing-main` and
  `--env signing`). Revoke the old certificate only after a leak: Gatekeeper can then reject the apps already signed
  with it.
- API key: create a new team key at App Store Connect (Users and Access, Integrations, Team Keys, role Developer),
  set `APPLE_API_KEY`, `APPLE_API_KEY_CONTENT` and `APPLE_API_ISSUER` (unchanged for the same team), then revoke the
  old key.
- Set a secret from a file without showing it: `base64 -i cert.p12 | gh secret set APPLE_CERTIFICATE --env signing` and
  `gh secret set APPLE_API_KEY_CONTENT --env signing < AuthKey_<id>.p8`, each again with `--env signing-main`.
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

## TestFlight of the phone app

The workflow is `testflight.yml`.

Once, at Apple: the App ID `dev.gravionlabs.poimen.mobile`, the app record in App Store Connect, an API key that may
upload builds (the team's TestFlight key, not the notarization key), and an App Store Connect profile
"Poimen App Store" for that App ID with the own distribution certificate. The certificate and the profile run out
after a year.

| Secret | Content |
| --- | --- |
| `IOS_ASC_KEY_ID`, `IOS_ASC_ISSUER_ID`, `IOS_ASC_KEY_CONTENT` | the API key: its id, the issuer id, the text of the `.p8` |
| `APPLE_TEAM_ID` | the team id |
| `IOS_DISTRIBUTION_P12_BASE64`, `IOS_DISTRIBUTION_P12_PASSWORD` | the `.p12` of the distribution certificate (legacy format), base64, and its password |
| `IOS_PROFILE_PHONE_BASE64` | the profile "Poimen App Store", base64 |

They are secrets of the `signing` environment of this repository, so only a run of `main` or `release/next` reads
them, after the approval: `gh secret set <NAME> --env signing`.

## Tests of the release scripts

The tests `scripts/<name>.test.sh` of `macos-signing`, `package-cli`, `fetch-nfpm`, `release-checksums`,
`homebrew-cask` and `aur-pkgbuild` run in two places:

- Before the merge, in the `release-scripts` job of `ci.yml`, which counts in `ci`: on pull requests and pushes to a
  release branch that change `scripts/`, a workflow or `packaging/nfpm-poimen-cli.yaml`, and always for a push to
  `main`. `macos-signing.test.sh` runs on a macOS runner, the others on Linux.
- In `release.yml`, in the job that uses the script, before it uses it.

## Order of a release

`release.yml` builds first and tags and publishes last (#2742):

1. `test`, then `Release draft` (rc: `Pre-release draft`): the version, and one draft release for it with
   `tauri/draft-release`. No commit and no tag.
2. The installers, the server, the CLI and srt are built from the commit of the run and uploaded into the draft. For a
   stable release each job first writes the version and the protocol table into its own checkout
   (`scripts/release-stamp.mjs`). `sbom` attaches `sbom.spdx.json`.
3. `checksums` attaches `SHA256SUMS` (it lists the SBOM) and attests the files of the draft.
4. `publish` runs `gh-release`: for a stable release one commit with the version, the protocol table and
   `CHANGELOG.md` on top of the built commit, pushed to `main` together with the tag, then the draft gets its notes
   and is published. When `main` moved since the run started, it fails before the first write. An rc gets only the tag,
   on the built commit (also when `release/next` moved), and is published as a pre-release.
5. Only then `release-next-version`, `close-delivered`, Homebrew and the AUR run.

A beta has no draft and no tag: its files are workflow artifacts.

`latest.json` in the draft already has the URLs `releases/download/v<version>/`. They work once the release is
published.

## Draft until complete

The release or pre-release is a draft until `publish`, visible only to people with write access. A macOS build whose
signature check failed is therefore never downloadable, and `releases/latest` keeps naming the previous release until
then. When a job before `publish` fails, there is no version commit, no changelog commit, no tag, no public release and
no closed issue; the run summary says so.

To finish the release:

- A failure that a retry fixes: "Re-run failed jobs" on the same run. The draft and its files are used again.
- A failure that needs a change, or `main` moved: fix it and release again (stable: the next push to `main`). A later
  run for the same version uses the same draft, deletes the files of the older commit and names its own; there is no
  second draft. Do not re-run the older run afterwards: its jobs refuse to upload into a draft that is not theirs
  (`scripts/release-draft-check.sh`).
- When `publish` failed after its push (the commit and the tag are on `main`): "Re-run failed jobs" on that run. It
  publishes the draft for the tag and writes no second commit.

**A version that is given up** (the next run computed another version, or nothing will be released) leaves its draft
behind. It blocks nothing and nobody outside sees it. Delete it by hand on the Releases page, or with
`gh release delete v<version> --yes`; do not add `--cleanup-tag`.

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

A failed build no longer causes this: the tag is pushed by `publish`, after all files were built and checked. It can
still happen when `publish` pushed the tag and then failed to publish the draft, or when somebody deleted the release.
Then:

1. If the run is still there, use "Re-run failed jobs" on it; the tag and the draft are reused.
2. If no release can be finished, do not dispatch on `main` (refused). Record the version as skipped: one line in its
   section of `CHANGELOG.md` and one line in the list below. The tag stays, and its changes ship in the next version.

Merging an empty release pull request does not repair such a tag: it releases nothing when `main` still has the tree of
the tag.

Versions recorded as skipped:

- 0.75.0: not released, the build hung; its changes ship in 0.76.0. The tag `v0.75.0` stays.
