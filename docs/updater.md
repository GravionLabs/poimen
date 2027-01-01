# Updates of the desktop application

poimen updates itself from the latest GitHub release. It checks only when the user clicks
**Check for updates** (status bar, next to the running version); the self-update makes no other network call.
The one other request of the app to its releases reads the release notes, and only when the user opens them: the command *Release Notes*, **Settings > General > Release notes** or the action of the message after an update.
`release_notes` asks the GitHub API for the 30 most recent releases of `GravionLabs/poimen` without a credential.
If a newer version exists, the status bar shows **Update available**; clicking it shows the release
notes and **Install and restart** in a popover above the status bar (Escape or a click outside closes it), which checks again, downloads, verifies and installs the newest update, then
restarts poimen. The version installed can therefore be newer than the one first shown; the status
bar names it. If the second check finds no update, nothing is installed and the status bar says
**Up to date**.

Terminals are not touched: `poimen-server` keeps them running, so closing or restarting poimen never closes a terminal or pane. On Windows a running `.exe` cannot be replaced, so poimen never starts the installed `poimen-server.exe` itself: it starts a copy under `%LOCALAPPDATA%\poimen-server\bin\<version>\`, and the installer can replace the installed file while that copy runs. The new version starts its own copy only when no server answers; the old server keeps running (and keeps the terminals) until it is stopped. Copies of other versions are removed when they are not running.

## Terminals and updates (`poimen-pty-host`)

Each terminal is owned by its own small process, `poimen-pty-host` ([ADR 0009](adr/0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md)), which ships next to `poimen-server` in every package (macOS `.dmg`, Windows installers, Linux `.deb`, `.rpm` and AppImage; `poimen-pty-host-rc` on the RC). It runs from the same place as the server:

- Windows and AppImage: from a per-version copy next to the server copy, `%LOCALAPPDATA%\poimen-server\bin\<version>\` or `$XDG_DATA_HOME/poimen-server/bin/<version>/`, so an update can replace the installed file while a host runs.
- macOS and the Linux packages: the installed binary.

On Linux with systemd the app starts the server in a transient user scope of its own (`systemd-run --user --scope`), so server and hosts are not in the cgroup of the app's scope that the desktop stops on logout (#1231). Terminals then survive closing or updating the app and logging out, as long as the user manager keeps running (lingering, `loginctl enable-linger`); a reboot ends them. Without systemd or when `systemd-run` fails the server is a plain child as before (`docs/protocol.md`, Lifecycle).

Copies of other versions are removed only when neither a server nor a host runs from them, so an update never touches a running host; a directory that is still in use is left whole and checked again at the next start.

**The first update to the version that ships the host ends the existing terminals once**, because the older server owns its terminals itself and ends them when it is restarted (the confirmation names them). From then on an update keeps the terminals: the new server reconnects to the running hosts.

After an update the old server still runs and is `outdated`. When a restart loses nothing, poimen restarts it by itself and says so in a toast ("poimen restarted poimen-server <old> as <new>; every terminal kept running"): every terminal runs in a host (`survives_restart`), no write grant is active, no MCP wait, scripted run or TUI is connected, and the app holds no prompt draft or pending question (#1293, ADR 0009 amendment). Otherwise the notice "poimen-server <old> is running, <new> is installed" with **Restart server** and **Later** stays as before. At most one automatic attempt per app session; a failed one shows the notice with the error. An `incompatible` server, a newer one and the server of a machine are never restarted by themselves.

A host is not replaced by an update, so a terminal keeps the host version it started with; a fix to the host applies to terminals started after the update. The host version of a running terminal is the `version` of its `hello` message (host protocol in `docs/protocol.md`); the version of an installed host is `poimen-pty-host --version`, and a host running from a copy shows its version in the directory name of its path (`ps`, Task Manager).

## The sandbox runtime (`srt`)

`srt` ([ADR 0044](adr/0044-sandbox-profiles-for-agent-processes.md)) is in no package and not in the SSH server archive, so an update does not bring it. Each release attaches it for Linux and macOS (x64, arm64) as `srt-<platform>.tar.gz`, covered by `SHA256SUMS` and the attestation.

## The script runner (`agent-scripts`)

The `agent-scripts` runner (ADR 0019) ships next to `poimen-server` in every package (`agent-scripts-rc` on the RC) and in the SSH server archive; a script pane runs it, the app finds it beside its own executable first, then on `PATH`. It is the binary of the tag poimen's `agent-scripts` dependency pins, so an update brings the runner of the new version; `agent-scripts --version` shows the runner's own version, not poimen's.

## Restart

After the install poimen restarts itself. Windows and Linux use Tauri's restart. On macOS Tauri's
restart runs `open -n` while the old process still runs, which gives a second Dock icon, so poimen
starts a detached helper (`/bin/sh`, no inherited stdio) that waits until the old process has ended
and then runs `open <bundle>` without `-n`: the two instances never run at once and the Dock shows
one icon. If the helper cannot be started the app stays open and the status bar says that the update
is installed and poimen has to be restarted by hand. An executable outside an `.app` bundle
(`tauri dev`) uses Tauri's restart. Check on macOS: after an update the Dock shows one poimen icon,
marked as running.

## Errors

The header names the failed step and shows the error text (select it to copy):

- **Update check failed**: the check itself did not work. **Try again** repeats it.
- **Update failed**: the update was found but could not be installed. It stays offered, and
  **Install and restart** checks again before the next download.

Common causes: no network connection; the release has no package for this platform; the download
was removed from the release; the signature does not match the public key.

## Signing

Update packages are signed with a Tauri updater key. This is separate from operating system code
signing of the macOS bundle (see [releasing.md](releasing.md)).

- The public key is `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`; the endpoint is
  `https://github.com/GravionLabs/poimen/releases/latest/download/latest.json`.
- The private key and its password are the secrets `TAURI_SIGNING_PRIVATE_KEY` and
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. `release.yml` passes them to `GravionLabs/ci/tauri/installers`,
  which hands them to `tauri-action`; it signs the update packages and uploads `latest.json` with
  the installers into the draft release. The draft has no tag yet, but the URLs in `latest.json` are already
  `releases/download/v<version>/`; `publish` creates the tag and makes the release public after all files were built
  ([releasing.md](releasing.md), "Order of a release"), so an installed app never sees a partial release.
- `src-tauri/tauri.bundle.conf.json` turns on `createUpdaterArtifacts`. Only `release.yml` passes it
  (`--config`), so local builds and `tauri dev` need no key.

The key pair was replaced on 2026-11-06 because the earlier private key was lost. The new private
key and its password are backed up in the owner's password manager. Installs made with the earlier
key cannot verify updates signed with the new one and must be reinstalled by hand once.

To make a new key: `pnpm tauri signer generate -w <file>`, then replace the public key in
`tauri.conf.json` and both secrets. Apps with the old key cannot verify updates signed with the
new one.

## Pre-releases

`release.yml` dispatched on `release/next` (channel rc, from the branch) publishes a GitHub **pre-release**
`v<x.y.z>-rc<nnn>` with installers (no `.msi` and no `.rpm`) for the RC test beside the release PR ([manual acceptance](manual-acceptance.md)). A dispatch on any other branch builds `<x.y.z>-beta<nnn>` installers as workflow
artifacts: no tag and no release.

Both are built for the build-time channel `rc` (`POIMEN_CHANNEL=rc`, overlay `src-tauri/tauri.rc.conf.json`):
**Poimen RC**, which installs next to the stable app (own identifier `dev.gravionlabs.poimen.rc`, binaries,
server socket, settings and hooks) and does not update itself:

- No updater artifacts and no `latest.json` (`createUpdaterArtifacts: false`), no update endpoint, and the
  updater plugin is not registered (`updater::enabled`); the status bar has no **Check for updates**. A newer
  RC is installed by hand over the older one.
- Stable installs never see a pre-release: the endpoint `releases/latest/download/latest.json` resolves
  through GitHub's "latest release", which is the most recent published release that is neither a
  pre-release nor a draft, and a pre-release has no `latest.json` anyway.
- The update items of the RC test (M-8, W-S-8, A-12) are checked on the stable app, when the release is
  published.
- Shared update channels (an RC that updates to the next RC) are #499.

## Turning the self-update off (`POIMEN_UPDATES`)

`POIMEN_UPDATES` is read at build time. Allowed values: `on` (also unset or empty, the default) and `off`; any other value fails the build. With `off` the build registers no updater plugin, `update_check` and `update_install` return an error, and the status bar has no **Check for updates** (the frontend reads `app_updates`). The channel stays as it is: `POIMEN_UPDATES=off pnpm portable` is still the stable app with its names, server, settings and hooks, unlike `POIMEN_CHANNEL=rc`. An rc build never updates itself, whatever the value.
How an organization builds such an app from its own copy: `docs/organization-build/README.md` and the guide page `site/guide/organization-build.md`.

## Limits

- Linux `.deb` installs are updated through the package manager; the in-app updater replaces
  AppImage, Windows and macOS installs.
- Versions before the first release with an updater key cannot update themselves; they need one
  manual install.
