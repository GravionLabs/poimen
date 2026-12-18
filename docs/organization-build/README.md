# Building poimen inside an organization

**Experimental:** this build has not yet run against a real JFrog Artifactory or a GitHub Enterprise Server copy; the check follows in #2206.

These files are examples for a build that reaches no public host: packages, crates and toolchains come from a JFrog Artifactory, and the code comes from a copy on GitHub Enterprise Server.
None of them is active in this repository.
Copy each one to the place its first comment names and replace the `<placeholders>`.

| File | Copy to | What it does |
|---|---|---|
| `npmrc.example` | `.npmrc` in the checkout | pnpm installs from the npm remote of Artifactory |
| `cargo-config.toml.example` | `.cargo/config.toml` in the checkout, or `~/.cargo/config.toml` | crates.io is replaced by the cargo remote of Artifactory; git dependencies are fetched by the `git` CLI |
| `gitconfig.example` | appended to `~/.gitconfig` | the git dependency `agent-scripts` comes from its mirror on GitHub Enterprise Server |
| `env.example.sh`, `env.example.ps1` | sourced before the build | rustup, Corepack (pnpm) and Node downloads go through Artifactory |

## What the build downloads

| Step | Source on the public internet | Replaced by |
|---|---|---|
| `pnpm install` | registry.npmjs.org, including `@gravionlabs/helix-*` and the prebuilt binaries of `esbuild`, `@parcel/watcher`, `lmdb` and `msgpackr-extract` (optional npm packages) | `npmrc.example` |
| pnpm itself (`packageManager` in `package.json`) | registry.npmjs.org through Corepack | `COREPACK_NPM_REGISTRY` in `env.example.*` |
| `cargo build` | crates.io (index on github.com), and the git dependency `agent-scripts` from github.com (`src-tauri/Cargo.toml`, `src-tauri/crates/poimen-server/Cargo.toml`) | `cargo-config.toml.example`, `gitconfig.example` |
| Rust toolchain (`rust-toolchain.toml`) | static.rust-lang.org through rustup | `RUSTUP_DIST_SERVER` and `RUSTUP_UPDATE_ROOT` in `env.example.*` |
| Node.js | nodejs.org | a Node install from Artifactory (generic remote), outside these files |

`pnpm portable` builds with `tauri build --no-bundle`, so it downloads none of the installer tools (NSIS, WiX, AppImage tools) that a full bundle fetches from github.com.
The end-to-end tests are not part of this build: `playwright install` downloads a browser from the Playwright CDN.

## Build

```sh
POIMEN_UPDATES=off pnpm portable
```

```powershell
$env:POIMEN_UPDATES = 'off'; pnpm portable
```

`POIMEN_UPDATES=off` turns the self-update off (see `docs/updater.md`), so the build never asks github.com for a new version.
