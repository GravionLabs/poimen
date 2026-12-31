# CI and releases

The workflows, Renovate, security features, packaged builds, macOS signing and the release flow.
The contributor rules (branches, merge methods, versioning, what `release.yml` does) are in `CONTRIBUTING.md`, "Releases"; change them there.

- `ci-and-releases/ci-workflow.md`: before you touch `ci.yml`, its required checks, `check:changed`, the ratchets job or the issue forms.
- `ci-and-releases/dependencies-and-security.md`: before you touch Renovate, action pins, cargo-deny or a security feature.
- `ci-and-releases/builds-and-signing.md`: before you touch sidecars, the server archive, the `poimen://` scheme, the portable build, macOS signing or the TestFlight workflow.
- `ci-and-releases/release-flow.md`: before you touch the release steps, pre-releases, the Homebrew cask, the AUR package or the changelog.

## Decisions

- [ADR 0039](../adr/0039-what-poimen-1-0-promises.md)
- [ADR 0043](../adr/0043-poimen-1-0-scope-and-release-gate-from-own-use.md)
- [ADR 0013](../adr/0013-install-poimen-server-on-a-machine-from-the-app.md)
- [ADR 0040](../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) "Agent scripts".
