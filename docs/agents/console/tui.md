# TUI

- ratatui and crossterm are dependencies of `poimen-console` only.
- The TUI never attaches to the terminal it runs in (`POIMEN_TERMINAL_ID`).
- The mouse reports no motion, and the characters of a report that arrives split after its `ESC` are dropped: split motion reports were typed into the pane.
- Git and `gh` reads of the sidebar run on a background thread, never on the render thread.
  A failed read stays empty, so spaces of a remote server show no repository tokens.
- `fuzzy.rs` with `rank` of `palette/rank.rs` is a port of `hxFuzzyRank` of `@gravionlabs/helix-ui`, which the app uses: they pass the same fixture cases.
- The recent palette entries are kept under `.local/state`, not in the config directory, whose watcher would reload the config.
- A palette entry counts as recent only when its command was started, not when it failed or was declined.
- Attention marks use the hook-reported agent status.
- There are no system notifications, only the list in the TUI.
- A config reload keeps the last valid config when the file is invalid, and a prefix that is already pressed stays pending.

## Decisions

- [ADR 0042](../../adr/0042-own-backend-one-poimen-binary-and-built-in-github-views-and-harnesses.md)
