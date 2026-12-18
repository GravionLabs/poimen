---
title: Build poimen for your organization
---

> [!WARNING]
> **Experimental.** This build is documented and its parts are tested, but it has not yet run against a real JFrog Artifactory or a GitHub Enterprise Server copy. The check follows in [#2206](https://github.com/GravionLabs/poimen/issues/2206); please [open an issue](https://github.com/GravionLabs/poimen/issues/new/choose) for what fails.

When your machines may not reach github.com, crates.io or the npm registry, build poimen yourself: the code comes from a copy on GitHub Enterprise Server, and packages, crates and toolchains come from a JFrog Artifactory. The result is the same stable app as the release, without the self-update.

The example files for this build are in [`docs/organization-build/`](https://github.com/GravionLabs/poimen/tree/main/docs/organization-build) of the repository. Every host in them is a `<placeholder>`; replace it with yours.

## What you need

- A machine that reaches both github.com and your GitHub Enterprise Server, to copy the code.
- In Artifactory: an npm remote of registry.npmjs.org, a cargo remote of crates.io (sparse index), a generic remote for rustup (static.rust-lang.org), and a Node.js install from it.
- On each build machine: git, Node.js with Corepack, rustup, and on Linux the Tauri packages (webkit2gtk, libayatana-appindicator, librsvg).

## Copy the code to GitHub Enterprise Server

On the machine that reaches both hosts, create two empty repositories on your server, `poimen` and `agent-scripts` (a git dependency of the server), then push `main` and the tags:

```sh
git clone https://github.com/GravionLabs/poimen.git
cd poimen
git remote add ghes https://<ghes-host>/<ghes-org>/poimen.git
git push ghes main --tags

git clone --bare https://github.com/GravionLabs/agent-scripts.git
git -C agent-scripts.git push --mirror https://<ghes-host>/<ghes-org>/agent-scripts.git
```

Build from a tag (`v<version>`): `main` holds the stable releases only.

## Point the build at Artifactory

Copy each example file to the place its first comment names and replace the placeholders:

| File | Copy to | What it does |
|---|---|---|
| `npmrc.example` | `.npmrc` in the checkout | pnpm installs from the npm remote; the token comes from `ARTIFACTORY_NPM_TOKEN` |
| `cargo-config.toml.example` | `.cargo/config.toml` in the checkout, or `~/.cargo/config.toml` | crates.io is replaced by the cargo remote; the token comes from `CARGO_REGISTRIES_ARTIFACTORY_TOKEN="Bearer <token>"` |
| `gitconfig.example` | appended to `~/.gitconfig` | `agent-scripts` comes from your copy; `Cargo.lock` keeps the github.com address and git rewrites it on every fetch |
| `env.example.sh`, `env.example.ps1` | sourced before the build | rustup and Corepack (pnpm) download through Artifactory, and the self-update is off |

Keep the tokens out of git: the example files read them from the environment.

## Build

Linux and macOS:

```sh
. docs/organization-build/env.example.sh
pnpm install
POIMEN_UPDATES=off pnpm portable
```

Windows (PowerShell):

```powershell
. docs/organization-build/env.example.ps1
pnpm install
$env:POIMEN_UPDATES = 'off'; pnpm portable
```

The app lands in `dist/portable/poimen-portable-<version>-<target>/`: the app next to `poimen-server`, `poimen-pty-host`, the console `poimen` and `agent-scripts`. Copy the folder where you want it and start the app from there; no installer is needed, and on macOS there is no `.app` bundle. `pnpm portable` builds no installers, so it downloads none of the installer tools.

To build on your server's CI instead, the repository has `.github/workflows/ci-enterprise.yml`: its comments list the repository variables (`NPM_REGISTRY`, `CARGO_SPARSE_INDEX`, `AGENT_SCRIPTS_MIRROR`, `RUSTUP_DIST_SERVER`, `RUSTUP_UPDATE_ROOT`, `ARTIFACTORY_UPLOAD_URL`) and the public workflows to disable in the copy. It uses no action, and on github.com it is skipped.

## What is different in this build

- **No self-update.** The status bar has no **Check for updates**, and the app never asks github.com for a new version.
- **GitHub views on your server.** Enter your server's host name under **Settings > Backend > Agents > GitHub hosts**, and log `gh` in to it (`gh auth login --hostname <ghes-host>`). poimen then recognizes its remotes like those of github.com and runs `gh` against the host of each repository.

<Screenshot src="settings-github-hosts-dark.png" light="settings-github-hosts-light.png" alt="Settings, Backend, Agents: the GitHub hosts field with the host name of a GitHub Enterprise Server" caption="Settings > Backend > Agents: the hosts of your GitHub Enterprise Server (demo data)." />

## Bring in a new version

On the machine that reaches both hosts, in the clone from above:

```sh
git pull
git push ghes main --tags
git -C ../agent-scripts.git fetch --prune
git -C ../agent-scripts.git push --mirror https://<ghes-host>/<ghes-org>/agent-scripts.git
```

Then build the new tag as above. Read `CHANGELOG.md` first: new packages and crates come through the Artifactory remotes without a change on your side, and settings of earlier releases are read as they are.

## When something goes wrong

| What you see | What to do |
|---|---|
| `pnpm install` asks registry.npmjs.org or fails with 401 | Check `.npmrc` in the checkout and that `ARTIFACTORY_NPM_TOKEN` is set. |
| Corepack downloads pnpm from the public registry | Source `env.example.sh` or `env.example.ps1` in the same shell before `pnpm install`. |
| `cargo` fails to fetch `agent-scripts` from github.com | Append `gitconfig.example` to `~/.gitconfig`; `git-fetch-with-cli = true` must be in the cargo config. |
| The build fails with a message about `POIMEN_UPDATES` | Only `on` and `off` are allowed. |
| Issues and pull requests of a repository on your server are missing | Add its host under **GitHub hosts** and run `gh auth login --hostname <ghes-host>`. |
