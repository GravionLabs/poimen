# CI and releases

The workflows, Renovate, security features, packaged builds, macOS signing and the release flow.
Notes follow the rules in `docs/agents-md-refs/notes.md`.
Read the topic file before you touch its topic.
The contributor rules (branches, merge methods, versioning, what `release.yml` does) are in `CONTRIBUTING.md`, "Releases"; change them there.

- `ci-and-releases/ci-workflow.md`: before you touch `ci.yml`, its required checks, `check:changed`, the ratchets job or the issue forms.
- `ci-and-releases/dependencies-and-security.md`: before you touch Renovate, action pins, cargo-deny or a security feature.
- `ci-and-releases/builds-and-signing.md`: before you touch sidecars, the server archive, the `poimen://` scheme, the portable build or macOS signing.
- `ci-and-releases/release-flow.md`: before you touch the release steps, pre-releases, the Homebrew cask or the changelog.

## Systems CI tests

- Linux (`ubuntu-24.04`): the frontend, the server crates and the app crate.
- Windows (`windows-latest`): the server crates without `poimen-relay`; the app crate is only linted.
- macOS (`macos-latest`, Apple silicon): the server crates; not the app crate, the Tauri build, the agent sandbox or e2e.

## Decisions

- [ADR 0039](../adr/0039-what-poimen-1-0-promises.md): what 1.x keeps compatible and the gate for releasing 1.0.
- [ADR 0043](../adr/0043-poimen-1-0-scope-and-release-gate-from-own-use.md): what 1.0 contains, the release gate from own use and the feature freeze (supersedes parts of ADR 0039).
- [ADR 0013](../adr/0013-install-poimen-server-on-a-machine-from-the-app.md): install `poimen-server` on a machine from the app, confirmed and checksum verified.
- [ADR 0040](../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) "Agent scripts": the runner and its binary, shipped from a pinned tag.
