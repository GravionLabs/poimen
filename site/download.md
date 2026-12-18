---
tableOfContents: false
---

# Download

The latest release of poimen, for 64-bit systems. The buttons resolve the installers of the newest release when the page opens; if that does not work, they lead to the page of the latest release.

<Downloads />

- Linux x64: `.AppImage` (runs anywhere), `.deb` (Debian, Ubuntu) and `.rpm` (Fedora, openSUSE). On Arch Linux: `yay -S poimen-bin` from the AUR.
- macOS: Apple Silicon (arm64) `.dmg`. There is no Intel build.
- Windows x64: `.exe` setup and `.msi`. The terminal server runs natively (named pipe, ConPTY); Windows support is new, see the [known limitations](/guide/installation#windows-x64).

No other tool is needed: the installers bundle `poimen-server`. The installers are **not code-signed** yet ([#45](https://github.com/GravionLabs/poimen/issues/45)), so macOS and Windows warn on the first start. [How to open the app](/guide/installation).

## Code signing policy

The Windows installers are **not code-signed yet**. poimen has applied to the open-source program of the SignPath Foundation. Once accepted, the Windows installers and executables get free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org). Only files that poimen's release workflow on GitHub Actions builds from the source code of [this repository](https://github.com/GravionLabs/poimen) are signed, and every release is approved by hand before it is signed. Until then, check a download with its `SHA256SUMS` and attestation, see [Verify the download](/guide/installation#verify-the-download).

Team roles:

- Committers and reviewers: [GravionLabs](https://github.com/GravionLabs)
- Approvers: [GravionLabs](https://github.com/GravionLabs)

Privacy: this program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. The agents you run in poimen, such as Claude Code or GitHub Copilot CLI, and `gh` follow their own privacy policies.
