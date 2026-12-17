# Source before the build: `. docs/organization-build/env.example.sh` after replacing the placeholders.
# rustup downloads the toolchain of rust-toolchain.toml through a generic remote of Artifactory.
export RUSTUP_DIST_SERVER="https://<artifactory-host>/artifactory/<rustup-remote>"
export RUSTUP_UPDATE_ROOT="https://<artifactory-host>/artifactory/<rustup-remote>/rustup"
# Corepack downloads pnpm (packageManager in package.json) from the npm remote.
export COREPACK_NPM_REGISTRY="https://<artifactory-host>/artifactory/api/npm/<npm-remote>"
# The build itself never needs github.com; the self-update is off.
export POIMEN_UPDATES=off
