# Dot-source before the build: `. docs/organization-build/env.example.ps1` after replacing the placeholders.
# rustup downloads the toolchain of rust-toolchain.toml through a generic remote of Artifactory.
$env:RUSTUP_DIST_SERVER = 'https://<artifactory-host>/artifactory/<rustup-remote>'
$env:RUSTUP_UPDATE_ROOT = 'https://<artifactory-host>/artifactory/<rustup-remote>/rustup'
# Corepack downloads pnpm (packageManager in package.json) from the npm remote.
$env:COREPACK_NPM_REGISTRY = 'https://<artifactory-host>/artifactory/api/npm/<npm-remote>'
# The build itself never needs github.com; the self-update is off.
$env:POIMEN_UPDATES = 'off'
