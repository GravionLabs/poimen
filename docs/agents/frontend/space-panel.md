# Project panel and its rail

Read before you touch the right-hand panel, its rail or one of its views.

## Decisions

- [ADR 0023](../../adr/0023-space-panel-on-the-right-beside-the-pane-editor.md): space panel on the right (Files, Changes, Checks) beside the pane editor.

## Notes

- User-visible text says "Project"; code ids keep `space-panel` and `toggleSpacePanel`.
- The rail is an `hx-activity-bar` placed straight in the shell's `activity-end` slot, not wrapped in a component, so the shell's child rules frame it.
  The toolbar has no button for the panel.
- A view is one entry of `SECTIONS` in `sections.ts`; a hidden view loses its rail item, and the panel falls back to Files while the chosen one is hidden.
- `ActiveSpace` is injected by `PanelViews`, so it follows tabs while the panel is hidden.
- A panel narrowed by a small window does not change the stored width.
- Changes lists paths relative to the repository top level, so it needs `repo_root`.
- Checks is never shown on `main` or `release/*`, which have no pull request entry.
