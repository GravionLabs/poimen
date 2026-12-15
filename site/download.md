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
