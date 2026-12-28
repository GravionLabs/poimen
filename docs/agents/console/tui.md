# TUI

Read before you touch the TUI: keys, mouse, sidebar, palette, attention or config reload.

- ratatui and crossterm are dependencies of `poimen-console` only.
- The TUI never attaches to the terminal it runs in (`POIMEN_TERMINAL_ID`).
- The mouse reports no motion, and the characters of a report that arrives split after its `ESC` are dropped: split motion reports were typed into the pane.
- Release builds abort on a panic, so the screen is also restored from a panic hook, not only on drop.
- Git and `gh` reads of the sidebar run on a background thread, never on the render thread.
  A failed read stays empty, so spaces of a remote server show no repository tokens.
- `fuzzy.rs` with `rank` of `palette/rank.rs` is a port of `hxFuzzyRank` of `@gravionlabs/helix-ui`, which the app uses: they pass the same fixture cases.
  A change of the matching in Helix is ported here.
- The recent palette entries are kept under `.local/state`, not in the config directory, whose watcher would reload the config.
- A palette entry counts as recent only when its command was started, not when it failed or was declined.
- While the palette is busy the detach keys still detach.
  The server has a task's space before the TUI has the result, and a swallowed detach hung a test.
- Attention marks use the hook-reported agent status; the app's run rule (`host["poimen.terminal"]`) is not applied in the TUI yet.
- There are no system notifications, only the list in the TUI.
- A config reload keeps the last valid config when the file is invalid, and a prefix that is already pressed stays pending.

## Decisions

Read the ADRs that bind your change before you make it.

- [ADR 0042](../../adr/0042-own-backend-one-poimen-binary-and-built-in-github-views-and-harnesses.md): tabs and splits owned by the server, shared code in `poimen-core`.
